//! Connection limiter (FD exhaustion guard), recursive directory manifest collection,
//! and bounded parallel TLS 1.3 TCP batch sender.

use crate::error::EngineError;
use crate::tcp_transport::{send_file_tcp, TransferProgress};
use std::io;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::sync::{mpsc, OwnedSemaphorePermit, Semaphore};
use zest_crypto::NodeIdentity;
use zest_protocol::CommitAck;

/// Guards concurrent socket/file-descriptor usage to avoid OS `EMFILE` exhaustion.
#[derive(Clone)]
pub struct ConnectionLimiter {
    semaphore: Arc<Semaphore>,
}

impl ConnectionLimiter {
    #[must_use]
    pub fn new(max_connections: usize) -> Self {
        Self {
            semaphore: Arc::new(Semaphore::new(max_connections.max(1))),
        }
    }

    pub async fn acquire(&self) -> Option<OwnedSemaphorePermit> {
        Arc::clone(&self.semaphore).acquire_owned().await.ok()
    }
}

/// A single discovered file paired with its manifest-relative path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveredFile {
    pub full_path: PathBuf,
    pub relative_path: String,
    pub byte_size: u64,
}

/// Result of a parallel batch send.
#[derive(Debug)]
pub struct BatchSendResult {
    pub path: PathBuf,
    pub result: Result<CommitAck, EngineError>,
}

/// Send multiple files in parallel over bounded TLS 1.3 TCP streams (typically 4–8 streams).
/// Eliminates per-file slow-start latency on photo/code batches while guarding OS file descriptors.
pub async fn send_batch_parallel(
    identity: Arc<NodeIdentity>,
    target_addr: SocketAddr,
    paths: Vec<PathBuf>,
    max_parallel: usize,
    progress_tx: Option<mpsc::Sender<TransferProgress>>,
) -> Vec<BatchSendResult> {
    let limiter = ConnectionLimiter::new(max_parallel.clamp(1, 16));
    let mut handles = Vec::with_capacity(paths.len());

    for path in paths {
        let id = Arc::clone(&identity);
        let lim = limiter.clone();
        let tx = progress_tx.clone();
        handles.push(tokio::spawn(async move {
            let _permit = lim.acquire().await;
            let result = send_file_tcp(&id, target_addr, &path, tx).await;
            BatchSendResult { path, result }
        }));
    }

    let mut results = Vec::with_capacity(handles.len());
    for handle in handles {
        if let Ok(res) = handle.await {
            results.push(res);
        }
    }
    results
}

/// Recursively collect all regular files inside `root`, preserving relative paths.
pub fn collect_directory_files(root: &Path) -> io::Result<Vec<DiscoveredFile>> {
    let mut out = Vec::new();
    if root.is_file() {
        let meta = std::fs::metadata(root)?;
        let name = root
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("file.bin")
            .to_string();
        out.push(DiscoveredFile {
            full_path: root.to_path_buf(),
            relative_path: name,
            byte_size: meta.len(),
        });
        return Ok(out);
    }

    visit_dir(root, root, &mut out)?;
    out.sort_by(|a, b| a.relative_path.cmp(&b.relative_path));
    Ok(out)
}

fn visit_dir(base: &Path, dir: &Path, out: &mut Vec<DiscoveredFile>) -> io::Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        let meta = entry.metadata()?;
        if meta.is_dir() {
            visit_dir(base, &path, out)?;
        } else if meta.is_file() {
            let rel = path
                .strip_prefix(base)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            out.push(DiscoveredFile {
                full_path: path,
                relative_path: rel,
                byte_size: meta.len(),
            });
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collects_nested_directory_tree() {
        let root = std::env::temp_dir().join(format!("zest_batch_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(root.join("sub")).expect("mkdir");
        std::fs::write(root.join("a.txt"), b"hello").expect("write a");
        std::fs::write(root.join("sub").join("b.txt"), b"world!").expect("write b");

        let files = collect_directory_files(&root).expect("collect");
        assert_eq!(files.len(), 2);
        assert_eq!(files[0].relative_path, "a.txt");
        assert_eq!(files[1].relative_path, "sub/b.txt");
        assert_eq!(files[1].byte_size, 6);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[allow(deprecated)]
    #[tokio::test]
    async fn parallel_batch_send_transfers_multiple_files() {
        let _ = rustls::crypto::ring::default_provider().install_default();

        let root = std::env::temp_dir().join(format!("zest_pbatch_{}", uuid::Uuid::new_v4()));
        let out_dir = root.join("rx");
        std::fs::create_dir_all(&out_dir).expect("mkdir");

        let f1 = root.join("one.txt");
        let f2 = root.join("two.txt");
        std::fs::write(&f1, b"first payload").expect("write 1");
        std::fs::write(&f2, b"second payload").expect("write 2");

        let sender = Arc::new(NodeIdentity::generate(zest_protocol::OsType::Windows).expect("id"));
        let receiver = Arc::new(NodeIdentity::generate(zest_protocol::OsType::Linux).expect("id"));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("addr");

        let rx_task = tokio::spawn(async move {
            let mut saved = Vec::new();
            for _ in 0..2 {
                let p = crate::tcp_transport::receive_once_tcp(Arc::clone(&receiver), &listener, &out_dir)
                    .await
                    .expect("rx ok");
                saved.push(p);
            }
            saved
        });

        let results = send_batch_parallel(sender, addr, vec![f1, f2], 2, None).await;
        assert_eq!(results.len(), 2);
        assert!(results.iter().all(|r| r.result.is_ok()));

        let saved = rx_task.await.expect("join ok");
        assert_eq!(saved.len(), 2);
        let _ = std::fs::remove_dir_all(&root);
    }
}
