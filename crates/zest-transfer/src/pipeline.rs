use crate::error::EngineError;
use std::path::Path;

/// Extensions that are already compressed and should bypass LZ4 compression.
const INCOMPRESSIBLE_EXTENSIONS: &[&str] = &[
    "mp4", "mkv", "mov", "avi", "webm", "jpg", "jpeg", "heic", "heif", "png", "webp", "gif",
    "zip", "7z", "rar", "zst", "gz", "xz", "bz2", "mp3", "aac", "flac", "ogg", "m4a", "pdf",
];

/// Returns `true` if the file extension is typically already compressed.
#[must_use]
pub fn should_skip_compression(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    INCOMPRESSIBLE_EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str())
}

/// Compress `input` with LZ4 only if it actually shrinks the payload.
/// Returns `(bytes, was_compressed)`.
#[must_use]
pub fn compress_if_beneficial(input: &[u8]) -> (Vec<u8>, bool) {
    let compressed = lz4_flex::compress_prepend_size(input);
    if compressed.len() < input.len() {
        (compressed, true)
    } else {
        (input.to_vec(), false)
    }
}

/// Decompress an LZ4 payload compressed with `compress_prepend_size`.
pub fn decompress_lz4(input: &[u8]) -> Result<Vec<u8>, EngineError> {
    lz4_flex::decompress_size_prepended(input)
        .map_err(|e| EngineError::Compression(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skips_media_extensions() {
        assert!(should_skip_compression(Path::new("movie.MP4")));
        assert!(should_skip_compression(Path::new("archive.zst")));
        assert!(!should_skip_compression(Path::new("main.rs")));
        assert!(!should_skip_compression(Path::new("logs.txt")));
    }

    #[test]
    fn lz4_roundtrip_on_compressible_data() {
        let input = vec![b'Z'; 64 * 1024];
        let (out, compressed) = compress_if_beneficial(&input);
        assert!(compressed);
        assert!(out.len() < input.len());
        let restored = decompress_lz4(&out).expect("decompress ok");
        assert_eq!(restored, input);
    }
}
