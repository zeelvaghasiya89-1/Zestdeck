use crate::error::StorageError;
use std::path::{Component, Path, PathBuf};

const WINDOWS_RESERVED_NAMES: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// Returns true if a filename stem matches a Windows reserved device name.
#[must_use]
pub fn is_windows_reserved_name(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or(name).to_ascii_uppercase();
    WINDOWS_RESERVED_NAMES.contains(&stem.as_str())
}

/// Sanitize an untrusted relative path from a transfer manifest.
///
/// Rejects directory traversal (`..`), strips absolute/root/drive prefixes,
/// and rewrites Windows reserved filenames with a leading `_`.
pub fn sanitize_relative_path(raw: &str) -> Result<PathBuf, StorageError> {
    if raw.is_empty() || raw.contains('\0') {
        return Err(StorageError::UnsafePath(raw.to_string()));
    }

    // Normalize backslashes so traversal attempts are caught uniformly on all OSes.
    let normalized = raw.replace('\\', "/");
    let path = Path::new(&normalized);
    let mut clean = PathBuf::new();

    for component in path.components() {
        match component {
            Component::Normal(seg) => {
                let s = seg.to_string_lossy();
                if s.is_empty() || s == "." {
                    continue;
                }
                if is_windows_reserved_name(&s) {
                    clean.push(format!("_{s}"));
                } else {
                    clean.push(s.as_ref());
                }
            }
            Component::ParentDir => {
                return Err(StorageError::UnsafePath(raw.to_string()));
            }
            Component::RootDir | Component::Prefix(_) | Component::CurDir => {
                // Strip absolute roots and drive prefixes.
            }
        }
    }

    if clean.as_os_str().is_empty() {
        return Err(StorageError::UnsafePath(raw.to_string()));
    }

    Ok(clean)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_parent_traversal() {
        assert!(sanitize_relative_path("../etc/passwd").is_err());
        assert!(sanitize_relative_path("a/../../secret.txt").is_err());
        assert!(sanitize_relative_path("a\\..\\b").is_err());
    }

    #[test]
    fn rewrites_windows_reserved_names() {
        let p = sanitize_relative_path("docs/CON.txt").expect("sanitized");
        assert_eq!(p, PathBuf::from("docs/_CON.txt"));
        assert!(is_windows_reserved_name("nul"));
        assert!(is_windows_reserved_name("COM1.log"));
        assert!(!is_windows_reserved_name("console.txt"));
    }

    #[test]
    fn strips_leading_slash() {
        let p = sanitize_relative_path("/tmp/photo.jpg").expect("sanitized");
        assert_eq!(p, PathBuf::from("tmp/photo.jpg"));
    }
}
