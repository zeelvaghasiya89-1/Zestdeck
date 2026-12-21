use crate::error::EngineError;
use crate::pipeline::{compress_if_beneficial, decompress_lz4, should_skip_compression};
use bytes::Bytes;
use rustls::pki_types::ServerName;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncSeekExt, AsyncWrite, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;
use tokio_rustls::{TlsAcceptor, TlsConnector};
use zest_crypto::{build_client_config, build_server_config, hash_file_stream, NodeIdentity};
use zest_protocol::{
    adaptive_block_size, Capability, ChunkFrame, ChunkFrameHeader, CommitAck, CommitRequest,
    CompressionPref, ControlMessage, FileId, FileMeta, FileResumeHint, Hello, OsType,
    PrepareTransfer, SessionId, TransferResponse, TransferStatus, FRAME_FLAG_COMPRESSED_LZ4,
    FRAME_FLAG_LAST_CHUNK, FRAME_HEADER_LEN, PROTOCOL_VERSION,
};
use zest_storage::{atomic_commit, sanitize_relative_path, staging_part_path};

/// Progress event emitted during an active file transfer.
#[derive(Debug, Clone)]
pub struct TransferProgress {
    pub file_name: String,
    pub bytes_transferred: u64,
    pub total_bytes: u64,
}

async fn write_control<W: AsyncWrite + Unpin>(
    writer: &mut W,
    msg: &ControlMessage,
) -> Result<(), EngineError> {
    let encoded = msg.encode()?;
    writer.write_all(&encoded).await?;
    writer.flush().await?;
    Ok(())
}

async fn read_control<R: AsyncRead + Unpin>(reader: &mut R) -> Result<ControlMessage, EngineError> {
    let len = reader.read_u32().await? as usize;
    let mut buf = vec![0u8; len];
    reader.read_exact(&mut buf).await?;
    Ok(ControlMessage::decode_payload(&buf)?)
}

/// Send a single file over TLS 1.3 TCP using adaptive blocks, smart LZ4, and BLAKE3 verification.
pub async fn send_file_tcp(
    identity: &NodeIdentity,
    target_addr: SocketAddr,
    file_path: &Path,
    progress_tx: Option<mpsc::Sender<TransferProgress>>,
) -> Result<CommitAck, EngineError> {
    let metadata = tokio::fs::metadata(file_path).await?;
    let total_bytes = metadata.len();
    let file_name = file_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("file.bin")
        .to_string();

    let block_size = adaptive_block_size(total_bytes);
    let (root_hash, _block_digests) = hash_file_stream(file_path, block_size)?;
    let skip_lz4 = should_skip_compression(file_path);

    let client_cfg = build_client_config()?;
    let connector = TlsConnector::from(client_cfg);
    let stream = TcpStream::connect(target_addr).await?;
    stream.set_nodelay(true)?;
    let server_name = ServerName::try_from("zestdeck.local".to_string())
        .map_err(|e| EngineError::InvalidAddress(e.to_string()))?;
    let mut tls = connector.connect(server_name, stream).await?;

    // 1. Hello
    let hello = ControlMessage::Hello(Hello {
        protocol_version: PROTOCOL_VERSION,
        node_id: identity.node_id,
        alias: identity.alias.clone(),
        os_type: OsType::current(),
        capabilities: vec![
            Capability::Lz4Compression,
            Capability::BaoVerifiedStreaming,
            Capability::ParallelTcp,
        ],
    });
    write_control(&mut tls, &hello).await?;
    let _peer_hello = read_control(&mut tls).await?;

    // 2. PrepareTransfer
    let session_id = SessionId::new();
    let file_id = FileId(1);
    let prepare = ControlMessage::PrepareTransfer(PrepareTransfer {
        session_id,
        files: vec![FileMeta {
            file_id,
            relative_path: file_name.clone(),
            byte_size: total_bytes,
            mime_type: "application/octet-stream".to_string(),
            block_size,
            root_hash,
            modified_ts: 0,
        }],
        total_bytes,
        compression_pref: if skip_lz4 {
            CompressionPref::None
        } else {
            CompressionPref::Auto
        },
    });
    write_control(&mut tls, &prepare).await?;

    // 3. TransferResponse
    let resp = read_control(&mut tls).await?;
    let ControlMessage::TransferResponse(tr) = resp else {
        return Err(EngineError::Rejected("unexpected response message".into()));
    };
    if tr.status != TransferStatus::Accepted {
        return Err(EngineError::Rejected(
            tr.reason.unwrap_or_else(|| "rejected by receiver".into()),
        ));
    }

    // 4. Stream chunk frames (honoring receiver's verified resume_offset when present)
    let resume_offset = tr
        .accepted_files
        .iter()
        .find(|h| h.file_id == file_id)
        .map_or(0, |h| h.resume_offset)
        .min(total_bytes);

    let mut file = tokio::fs::File::open(file_path).await?;
    if resume_offset > 0 {
        file.seek(std::io::SeekFrom::Start(resume_offset)).await?;
    }
    let mut buf = vec![0u8; block_size as usize];
    let mut offset: u64 = resume_offset;
    let mut block_index: u32 = (resume_offset / u64::from(block_size)) as u32;

    loop {
        let n = file.read(&mut buf).await?;
        if n == 0 && total_bytes > 0 {
            break;
        }
        let is_last = total_bytes == 0 || (offset + n as u64) >= total_bytes;
        let (payload_bytes, compressed) = if skip_lz4 || n == 0 {
            (buf[..n].to_vec(), false)
        } else {
            compress_if_beneficial(&buf[..n])
        };

        let mut flags = 0u8;
        if compressed {
            flags |= FRAME_FLAG_COMPRESSED_LZ4;
        }
        if is_last {
            flags |= FRAME_FLAG_LAST_CHUNK;
        }

        let frame = ChunkFrame::new(
            file_id,
            block_index,
            offset,
            flags,
            Bytes::new(),
            Bytes::from(payload_bytes),
        );
        tls.write_all(&frame.encode()).await?;

        offset += n as u64;
        block_index = block_index.saturating_add(1);

        if let Some(tx) = &progress_tx {
            let _ = tx
                .try_send(TransferProgress {
                    file_name: file_name.clone(),
                    bytes_transferred: offset,
                    total_bytes,
                });
        }

        if is_last {
            break;
        }
    }
    tls.flush().await?;

    // 5. CommitRequest & Ack
    write_control(
        &mut tls,
        &ControlMessage::CommitRequest(CommitRequest {
            session_id,
            file_id,
            final_root_hash: root_hash,
        }),
    )
    .await?;

    let ack_msg = read_control(&mut tls).await?;
    match ack_msg {
        ControlMessage::CommitAck(ack) if ack.verified => Ok(ack),
        ControlMessage::CommitAck(_) => Err(EngineError::IntegrityMismatch(file_id.0)),
        _ => Err(EngineError::Rejected("unexpected commit ack".into())),
    }
}

/// Bind a TLS 1.3 TCP listener and receive a single incoming file into `output_dir`.
/// Returns the final committed path on disk.
pub async fn receive_once_tcp(
    identity: Arc<NodeIdentity>,
    listener: &TcpListener,
    output_dir: &Path,
) -> Result<PathBuf, EngineError> {
    let (stream, _) = listener.accept().await?;
    receive_stream(identity,stream,output_dir).await
}

/// Receive an already accepted legacy transfer, independently of the discovery window.
pub async fn receive_stream(identity:Arc<NodeIdentity>,stream:tokio::net::TcpStream,output_dir:&Path) -> Result<PathBuf,EngineError> {
    let server_cfg = build_server_config(&identity)?;
    let acceptor = TlsAcceptor::from(server_cfg);
    stream.set_nodelay(true)?;
    let mut tls = acceptor.accept(stream).await?;

    // 1. Hello exchange
    let _peer_hello = read_control(&mut tls).await?;
    write_control(
        &mut tls,
        &ControlMessage::Hello(Hello {
            protocol_version: PROTOCOL_VERSION,
            node_id: identity.node_id,
            alias: identity.alias.clone(),
            os_type: OsType::current(),
            capabilities: vec![
                Capability::Lz4Compression,
                Capability::BaoVerifiedStreaming,
                Capability::ParallelTcp,
            ],
        }),
    )
    .await?;

    // 2. PrepareTransfer
    let ControlMessage::PrepareTransfer(prep) = read_control(&mut tls).await? else {
        return Err(EngineError::Rejected("expected PrepareTransfer".into()));
    };
    let Some(file_meta) = prep.files.first() else {
        return Err(EngineError::Rejected("empty file manifest".into()));
    };

    let clean_rel = sanitize_relative_path(&file_meta.relative_path)?;
    let part_path = staging_part_path(output_dir, &clean_rel.to_string_lossy(), prep.session_id);
    if let Some(parent) = part_path.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }

    // 3. Accept transfer
    write_control(
        &mut tls,
        &ControlMessage::TransferResponse(TransferResponse {
            session_id: prep.session_id,
            status: TransferStatus::Accepted,
            accepted_files: vec![FileResumeHint {
                file_id: file_meta.file_id,
                resume_offset: 0,
                existing_block_hashes: Vec::new(),
            }],
            reason: None,
        }),
    )
    .await?;

    // 4. Receive chunk frames & hash on the fly
    let mut out_file = tokio::fs::File::create(&part_path).await?;
    let mut hasher = blake3::Hasher::new();
    let mut hdr_buf = [0u8; FRAME_HEADER_LEN];

    loop {
        tls.read_exact(&mut hdr_buf).await?;
        let header = ChunkFrameHeader::decode(&hdr_buf)?;

        let mut bao_buf = vec![0u8; header.bao_slice_len as usize];
        if !bao_buf.is_empty() {
            tls.read_exact(&mut bao_buf).await?;
        }

        let mut payload_buf = vec![0u8; header.payload_len as usize];
        if !payload_buf.is_empty() {
            tls.read_exact(&mut payload_buf).await?;
        }

        let plain = if header.is_compressed() {
            decompress_lz4(&payload_buf)?
        } else {
            payload_buf
        };

        hasher.update(&plain);
        out_file.write_all(&plain).await?;

        if header.is_last() {
            break;
        }
    }
    out_file.flush().await?;
    drop(out_file);

    // 5. Verify & atomic commit
    let ControlMessage::CommitRequest(commit) = read_control(&mut tls).await? else {
        return Err(EngineError::Rejected("expected CommitRequest".into()));
    };

    let computed = *hasher.finalize().as_bytes();
    let verified = computed == commit.final_root_hash && computed == file_meta.root_hash;
    if !verified {
        let _ = tokio::fs::remove_file(&part_path).await;
        write_control(
            &mut tls,
            &ControlMessage::CommitAck(CommitAck {
                session_id: prep.session_id,
                file_id: file_meta.file_id,
                verified: false,
                saved_name: None,
            }),
        )
        .await?;
        return Err(EngineError::IntegrityMismatch(file_meta.file_id.0));
    }

    let desired_dest = output_dir.join(clean_rel);
    let final_path = atomic_commit(&part_path, &desired_dest)?;
    let saved_name = final_path
        .file_name()
        .and_then(|s| s.to_str())
        .map(ToOwned::to_owned);

    write_control(
        &mut tls,
        &ControlMessage::CommitAck(CommitAck {
            session_id: prep.session_id,
            file_id: file_meta.file_id,
            verified: true,
            saved_name,
        }),
    )
    .await?;

    Ok(final_path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[allow(deprecated)]
    #[tokio::test]
    async fn end_to_end_tls_file_transfer() {
        let _ = rustls::crypto::ring::default_provider().install_default();

        let dir = std::env::temp_dir().join(format!("zest_e2e_{}", uuid::Uuid::new_v4()));
        let out_dir = dir.join("received");
        std::fs::create_dir_all(&out_dir).expect("mkdir");

        let src_file = dir.join("hello.txt");
        let content = b"ZestDeck local transfer payload!".repeat(4096);
        std::fs::write(&src_file, &content).expect("write src");

        let sender_id = NodeIdentity::generate(OsType::Windows).expect("sender id");
        let receiver_id = Arc::new(NodeIdentity::generate(OsType::Linux).expect("receiver id"));

        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("local addr");

        let rx_task = tokio::spawn(async move {
            receive_once_tcp(receiver_id, &listener, &out_dir).await
        });

        let ack = send_file_tcp(&sender_id, addr, &src_file, None)
            .await
            .expect("send ok");
        assert!(ack.verified);

        let saved_path = rx_task.await.expect("join ok").expect("receive ok");
        let received = std::fs::read(&saved_path).expect("read received");
        assert_eq!(received, content);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
