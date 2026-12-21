use crate::error::StorageError;
use std::path::{Path, PathBuf};
use zest_protocol::SessionId;

/// Compute the temporary `.part` staging path under `<base_dir>/.zestdeck/`.
#[must_use]
pub fn staging_part_path(base_dir: &Path, filename: &str, session_id: SessionId) -> PathBuf {
    let safe_name = filename.replace(['/', '\\'], "_");
    base_dir
        .join(".zestdeck")
        .join(format!("{safe_name}.{session_id}.part"))
}

/// Resolve filename collisions by appending ` (1)`, ` (2)`, etc.
#[must_use]
pub fn resolve_collision(target: &Path) -> PathBuf {
    if !target.exists() {
        return target.to_path_buf();
    }

    let parent = target.parent().unwrap_or_else(|| Path::new("."));
    let stem = target
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("file");
    let ext = target.extension().and_then(|e| e.to_str());

    let mut index = 1u32;
    loop {
        let candidate_name = match ext {
            Some(e) => format!("{stem} ({index}).{e}"),
            None => format!("{stem} ({index})"),
        };
        let candidate = parent.join(candidate_name);
        if !candidate.exists() {
            return candidate;
        }
        index = index.saturating_add(1);
    }
}

/// Atomically move a verified `.part` staging file into its final destination.
pub fn atomic_commit(part_path: &Path, desired_dest: &Path) -> Result<PathBuf, StorageError> {
    if let Some(parent) = desired_dest.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let final_dest = resolve_collision(desired_dest);
    std::fs::rename(part_path, &final_dest)?;
    Ok(final_dest)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collision_resolution_appends_index() {
        let dir = std::env::temp_dir().join(format!("zest_test_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).expect("mkdir");
        let base = dir.join("report.pdf");
        std::fs::write(&base, b"a").expect("write");

        let next = resolve_collision(&base);
        assert_eq!(next, dir.join("report (1).pdf"));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
