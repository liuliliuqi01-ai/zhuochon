use std::path::Path;
use std::thread;
use std::time::Duration;

use rusqlite::{params, Connection};

use crate::json::JsonValue;
use crate::session::{Session, SessionError};

const WRITE_MAX_RETRIES: u32 = 15;
const RETRY_MIN_MS: u64 = 20;
const RETRY_MAX_MS: u64 = 150;
const CHECKPOINT_INTERVAL: u32 = 50;

/// SQLite-backed session storage with WAL mode and jittered write retries.
///
/// WAL mode allows concurrent readers during writes. The random jitter between
/// retries avoids thundering-herd contention when multiple agents write simultaneously.
pub struct SqliteSessionStorage {
    conn: Connection,
    write_count: u32,
}

impl SqliteSessionStorage {
    pub fn open(path: impl AsRef<Path>) -> Result<Self, StorageError> {
        let conn = Connection::open(path).map_err(StorageError::Db)?;
        conn.execute_batch(
            "PRAGMA journal_mode=WAL;
             PRAGMA synchronous=NORMAL;
             CREATE TABLE IF NOT EXISTS sessions (
                 id          TEXT PRIMARY KEY,
                 data        TEXT NOT NULL,
                 updated_at  INTEGER NOT NULL
             );",
        )
        .map_err(StorageError::Db)?;
        Ok(Self {
            conn,
            write_count: 0,
        })
    }

    /// Persist a session, retrying up to 15 times with random jitter on busy errors.
    pub fn save(&mut self, id: &str, session: &Session) -> Result<(), StorageError> {
        let data = session.to_json().render();
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs() as i64;

        let mut retries = 0u32;
        loop {
            match self.conn.execute(
                "INSERT OR REPLACE INTO sessions (id, data, updated_at) VALUES (?1, ?2, ?3)",
                params![id, data, now],
            ) {
                Ok(_) => break,
                Err(rusqlite::Error::SqliteFailure(err, _))
                    if err.code == rusqlite::ErrorCode::DatabaseBusy
                        && retries < WRITE_MAX_RETRIES =>
                {
                    retries += 1;
                    thread::sleep(Duration::from_millis(random_jitter_ms(
                        RETRY_MIN_MS,
                        RETRY_MAX_MS,
                    )));
                }
                Err(e) => return Err(StorageError::Db(e)),
            }
        }

        self.write_count += 1;
        if self.write_count % CHECKPOINT_INTERVAL == 0 {
            // PASSIVE: flush WAL to main DB without blocking active readers
            let _ = self.conn.execute_batch("PRAGMA wal_checkpoint(PASSIVE)");
        }

        Ok(())
    }

    /// Load a session by id. Returns `None` if not found.
    pub fn load(&self, id: &str) -> Result<Option<Session>, StorageError> {
        let mut stmt = self
            .conn
            .prepare("SELECT data FROM sessions WHERE id = ?1")
            .map_err(StorageError::Db)?;

        let mut rows = stmt
            .query_map(params![id], |row| row.get::<_, String>(0))
            .map_err(StorageError::Db)?;

        match rows.next() {
            None => Ok(None),
            Some(Err(e)) => Err(StorageError::Db(e)),
            Some(Ok(data)) => {
                let value = JsonValue::parse(&data).map_err(|e| {
                    StorageError::Session(SessionError::Format(e.to_string()))
                })?;
                let session =
                    Session::from_json(&value).map_err(StorageError::Session)?;
                Ok(Some(session))
            }
        }
    }

    /// List all stored session ids ordered by most recently updated.
    pub fn list_ids(&self) -> Result<Vec<String>, StorageError> {
        let mut stmt = self
            .conn
            .prepare("SELECT id FROM sessions ORDER BY updated_at DESC")
            .map_err(StorageError::Db)?;
        let ids = stmt
            .query_map([], |row| row.get::<_, String>(0))
            .map_err(StorageError::Db)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(StorageError::Db)?;
        Ok(ids)
    }

    /// Delete a session by id.
    pub fn delete(&self, id: &str) -> Result<(), StorageError> {
        self.conn
            .execute("DELETE FROM sessions WHERE id = ?1", params![id])
            .map_err(StorageError::Db)?;
        Ok(())
    }
}

#[derive(Debug)]
pub enum StorageError {
    Db(rusqlite::Error),
    Session(SessionError),
}

impl std::fmt::Display for StorageError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Db(e) => write!(f, "storage db error: {e}"),
            Self::Session(e) => write!(f, "storage session error: {e}"),
        }
    }
}

impl std::error::Error for StorageError {}

/// Random jitter in [min, max] ms using getrandom for entropy.
fn random_jitter_ms(min: u64, max: u64) -> u64 {
    let mut buf = [0u8; 8];
    getrandom::getrandom(&mut buf).unwrap_or(());
    let n = u64::from_le_bytes(buf);
    min + n % (max - min + 1)
}
