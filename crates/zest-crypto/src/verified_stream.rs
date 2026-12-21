use std::io::{self, Read};
use std::path::Path;

/// 16 KiB chunk group size used for streaming integrity verification (matching Bao-tree group log 4).
pub const CHUNK_GROUP_BYTES: usize = 16 * 1024;

/// BLAKE3 digest for a single verified block/chunk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChunkGroupDigest {
    pub index: u32,
    pub digest: [u8; 32],
}

/// Compute BLAKE3 hash of an in-memory byte slice.
#[must_use]
pub fn hash_bytes(data: &[u8]) -> [u8; 32] {
    *blake3::hash(data).as_bytes()
}

/// Stream-hash a file on disk using constant 64 KiB memory buffers.
/// Returns `(root_hash, per_block_digests)`.
pub fn hash_file_stream(path: &Path, block_size: u32) -> io::Result<([u8; 32], Vec<[u8; 32]>)> {
    let mut file = std::fs::File::open(path)?;
    let mut root_hasher = blake3::Hasher::new();
    let mut block_digests = Vec::new();
    let mut block_hasher = blake3::Hasher::new();
    let mut block_bytes_seen: usize = 0;
    let block_limit = block_size.max(CHUNK_GROUP_BYTES as u32) as usize;

    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        let slice = &buf[..n];
        root_hasher.update(slice);

        let mut offset = 0;
        while offset < slice.len() {
            let remaining_in_block = block_limit - block_bytes_seen;
            let take = remaining_in_block.min(slice.len() - offset);
            block_hasher.update(&slice[offset..offset + take]);
            block_bytes_seen += take;
            offset += take;

            if block_bytes_seen == block_limit {
                block_digests.push(*block_hasher.finalize().as_bytes());
                block_hasher.reset();
                block_bytes_seen = 0;
            }
        }
    }

    if block_bytes_seen > 0 {
        block_digests.push(*block_hasher.finalize().as_bytes());
    }

    Ok((*root_hasher.finalize().as_bytes(), block_digests))
}

/// Verify that a received chunk's uncompressed bytes match its expected BLAKE3 digest.
#[must_use]
pub fn verify_chunk_digest(data: &[u8], expected: &[u8; 32]) -> bool {
    blake3::hash(data).as_bytes() == expected
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verify_chunk_digest_checks_integrity() {
        let data = b"zestdeck verified chunk payload";
        let digest = hash_bytes(data);
        assert!(verify_chunk_digest(data, &digest));
        assert!(!verify_chunk_digest(b"tampered", &digest));
    }
}
