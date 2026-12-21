use crate::error::StorageError;
use rusqlite::{params, Connection, OptionalExtension};
use std::path::Path;
use zest_protocol::{FileId, NodeId, SessionId};

/// Persisted record of a mutually trusted peer device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrustedDevice {
    pub node_id: NodeId,
    pub alias: String,
    pub os_type: String,
    pub quick_save: bool,
    pub paired_at: i64,
}

/// Completed or failed transfer audit record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryRecord {
    pub id: i64,
    pub session_id: String,
    pub peer_alias: String,
    pub file_count: i64,
    pub total_bytes: u64,
    pub status: String,
    pub completed_at: i64,
}

/// Embedded SQLite store for trusted peers, resume offsets, and transfer history.
pub struct StorageDb {
    conn: Connection,
}

impl StorageDb {
    /// Open or create the SQLite database at `path` and run schema migrations.
    pub fn open(path: &Path) -> Result<Self, StorageError> {
        let conn = Connection::open(path)?;
        let db = Self { conn };
        db.init_schema()?;
        Ok(db)
    }

    /// Open an in-memory database (useful for tests).
    pub fn open_in_memory() -> Result<Self, StorageError> {
        let conn = Connection::open_in_memory()?;
        let db = Self { conn };
        db.init_schema()?;
        Ok(db)
    }

    fn init_schema(&self) -> Result<(), StorageError> {
        self.conn.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS trusted_devices (
                node_id BLOB PRIMARY KEY,
                alias TEXT NOT NULL,
                os_type TEXT NOT NULL,
                quick_save INTEGER NOT NULL DEFAULT 0,
                paired_at INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS transfer_sessions (
                session_id TEXT PRIMARY KEY,
                direction TEXT NOT NULL,
                peer_node_id BLOB NOT NULL,
                state TEXT NOT NULL,
                total_bytes INTEGER NOT NULL,
                created_at INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS file_progress (
                session_id TEXT NOT NULL,
                file_id INTEGER NOT NULL,
                relative_path TEXT NOT NULL,
                temp_path TEXT NOT NULL,
                verified_offset INTEGER NOT NULL DEFAULT 0,
                root_hash BLOB NOT NULL,
                PRIMARY KEY (session_id, file_id)
            );

            CREATE TABLE IF NOT EXISTS transfer_history (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                session_id TEXT NOT NULL,
                peer_alias TEXT NOT NULL,
                file_count INTEGER NOT NULL,
                total_bytes INTEGER NOT NULL,
                status TEXT NOT NULL,
                completed_at INTEGER NOT NULL
            );
            ",
        )?;
        Ok(())
    }

    pub fn upsert_trusted_device(&self, device: &TrustedDevice) -> Result<(), StorageError> {
        self.conn.execute(
            "INSERT INTO trusted_devices (node_id, alias, os_type, quick_save, paired_at)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(node_id) DO UPDATE SET
               alias = excluded.alias,
               os_type = excluded.os_type,
               quick_save = excluded.quick_save",
            params![
                device.node_id.as_bytes().as_slice(),
                device.alias,
                device.os_type,
                i32::from(device.quick_save),
                device.paired_at,
            ],
        )?;
        Ok(())
    }

    pub fn get_trusted_device(
        &self,
        node_id: &NodeId,
    ) -> Result<Option<TrustedDevice>, StorageError> {
        let row = self
            .conn
            .query_row(
                "SELECT node_id, alias, os_type, quick_save, paired_at
                 FROM trusted_devices WHERE node_id = ?1",
                params![node_id.as_bytes().as_slice()],
                |r| {
                    let blob: Vec<u8> = r.get(0)?;
                    let mut arr = [0u8; 32];
                    if blob.len() == 32 {
                        arr.copy_from_slice(&blob);
                    }
                    Ok(TrustedDevice {
                        node_id: NodeId(arr),
                        alias: r.get(1)?,
                        os_type: r.get(2)?,
                        quick_save: r.get::<_, i32>(3)? != 0,
                        paired_at: r.get(4)?,
                    })
                },
            )
            .optional()?;
        Ok(row)
    }

    pub fn update_file_progress(
        &self,
        session_id: SessionId,
        file_id: FileId,
        relative_path: &str,
        temp_path: &str,
        verified_offset: u64,
        root_hash: &[u8; 32],
    ) -> Result<(), StorageError> {
        self.conn.execute(
            "INSERT INTO file_progress (session_id, file_id, relative_path, temp_path, verified_offset, root_hash)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(session_id, file_id) DO UPDATE SET
               verified_offset = excluded.verified_offset,
               temp_path = excluded.temp_path",
            params![
                session_id.to_string(),
                file_id.0,
                relative_path,
                temp_path,
                verified_offset as i64,
                root_hash.as_slice(),
            ],
        )?;
        Ok(())
    }

    pub fn get_file_offset(
        &self,
        session_id: SessionId,
        file_id: FileId,
    ) -> Result<Option<u64>, StorageError> {
        let row = self
            .conn
            .query_row(
                "SELECT verified_offset FROM file_progress WHERE session_id = ?1 AND file_id = ?2",
                params![session_id.to_string(), file_id.0],
                |r| r.get::<_, i64>(0),
            )
            .optional()?;
        Ok(row.map(|v| v as u64))
    }

    pub fn record_history(
        &self,
        session_id: SessionId,
        peer_alias: &str,
        file_count: i64,
        total_bytes: u64,
        status: &str,
        completed_at: i64,
    ) -> Result<(), StorageError> {
        self.conn.execute(
            "INSERT INTO transfer_history (session_id, peer_alias, file_count, total_bytes, status, completed_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                session_id.to_string(),
                peer_alias,
                file_count,
                total_bytes as i64,
                status,
                completed_at,
            ],
        )?;
        Ok(())
    }

    pub fn list_history(&self, limit: i64) -> Result<Vec<HistoryRecord>, StorageError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, session_id, peer_alias, file_count, total_bytes, status, completed_at
             FROM transfer_history ORDER BY id DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit], |r| {
            Ok(HistoryRecord {
                id: r.get(0)?,
                session_id: r.get(1)?,
                peer_alias: r.get(2)?,
                file_count: r.get(3)?,
                total_bytes: r.get::<_, i64>(4)? as u64,
                status: r.get(5)?,
                completed_at: r.get(6)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trusted_device_and_progress_roundtrip() {
        let db = StorageDb::open_in_memory().expect("db opened");
        let node = NodeId([0x42; 32]);
        let device = TrustedDevice {
            node_id: node,
            alias: "Zesty-Fox-Win".into(),
            os_type: "windows".into(),
            quick_save: true,
            paired_at: 1_700_000_000,
        };
        db.upsert_trusted_device(&device).expect("insert ok");
        let loaded = db.get_trusted_device(&node).expect("query ok");
        assert_eq!(loaded, Some(device));

        let sid = SessionId::new();
        let fid = FileId(1);
        db.update_file_progress(sid, fid, "video.mp4", ".part", 524_288, &[0xAA; 32])
            .expect("progress ok");
        assert_eq!(db.get_file_offset(sid, fid).expect("ok"), Some(524_288));
    }
}
