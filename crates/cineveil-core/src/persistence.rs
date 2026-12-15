//! SQLite persistence with strict cache/durable boundary and corruption salvage
//! (`PERSIST-SQLITE-001`, inheriting Screenbox ADR-0001).
//!
//! - **Rebuildable caches**: `library_folders`, `media_records`, `playback_progress`, `recent_entries`.
//!   Column drift triggers single-table drop & recreate without touching user playlists.
//! - **Durable user data**: `playlists`, `playlist_items` (`ON DELETE CASCADE`), protected by
//!   non-destructive `PRAGMA user_version` migrations.
//! - **Corruption recovery**: triggered *strictly* on `SQLITE_CORRUPT` (11) or `SQLITE_NOTADB` (26),
//!   attempting read-only row-by-row playlist salvage, quarantining `<db>.corrupt` (or timestamped
//!   fallback if read-only), cleaning `-wal`/`-shm`, recreating the database, and restoring playlists.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, ErrorCode, OpenFlags, params};
use serde::{Deserialize, Serialize};
use tracing::{info, warn};

use crate::media::{MediaKind, display_title_from_location};
use crate::progress::PlaybackProgressEntry;
use crate::queue::RecentKind;

pub const DB_FILE_NAME: &str = "cineveil.db";
pub const CURRENT_DURABLE_SCHEMA_VERSION: i32 = 1;
pub const MAX_RECENT_ENTRIES: usize = 100;

#[derive(Debug, thiserror::Error)]
pub enum PersistenceError {
    #[error("sqlite error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("i/o error: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MediaRecord {
    pub path: String,
    pub title: String,
    pub media_kind: MediaKind,
    pub date_added_unix_ms: i64,
    pub duration_ms: i64,
    pub year: u32,
    pub artist: String,
    pub album: String,
    pub genre: String,
    pub width: u32,
    pub height: u32,
    pub size_bytes: u64,
}

impl MediaRecord {
    #[must_use]
    pub fn minimal(path: impl Into<String>, media_kind: MediaKind) -> Self {
        let path = path.into();
        let title = display_title_from_location(&path);
        Self {
            path,
            title,
            media_kind,
            date_added_unix_ms: now_unix_ms(),
            duration_ms: 0,
            year: 0,
            artist: String::new(),
            album: String::new(),
            genre: String::new(),
            width: 0,
            height: 0,
            size_bytes: 0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecentEntry {
    pub id: String,
    pub kind: RecentKind,
    pub source_id: String,
    pub title: String,
    pub subtitle: Option<String>,
    pub last_played_unix_ms: i64,
    pub media_record: Option<MediaRecord>,
    #[serde(default)]
    pub duration_ms: i64,
    #[serde(default)]
    pub resume_position_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaylistRecord {
    pub id: String,
    pub display_name: String,
    pub last_updated_unix_ms: i64,
    pub items: Vec<MediaRecord>,
}

#[derive(Debug, Clone, Default)]
pub struct LibraryCacheSnapshot {
    pub folder_paths: Vec<String>,
    pub records: Vec<MediaRecord>,
}

/// Thread-safe handle for `cineveil.db` reusing a single configured WAL connection
/// (`foreign_keys=ON`, `synchronous=NORMAL`, `busy_timeout=5s`, cached prepared statements).
#[derive(Clone)]
pub struct CineveilDb {
    db_path: PathBuf,
    conn: Arc<Mutex<Connection>>,
}

impl std::fmt::Debug for CineveilDb {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CineveilDb")
            .field("db_path", &self.db_path)
            .finish()
    }
}

impl CineveilDb {
    /// Open or initialize `cineveil.db` inside `folder`, running schema checks and
    /// corruption recovery strictly on `SQLITE_CORRUPT` / `SQLITE_NOTADB`.
    pub fn open_in_folder(folder: &Path) -> Result<Self, PersistenceError> {
        std::fs::create_dir_all(folder)?;
        let db_path = folder.join(DB_FILE_NAME);
        Self::open_path(db_path)
    }

    pub fn open_path(db_path: PathBuf) -> Result<Self, PersistenceError> {
        if let Some(parent) = db_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = match Self::ensure_schema(&db_path) {
            Ok(conn) => conn,
            Err(PersistenceError::Sqlite(ref err)) if is_database_corrupt(err) => {
                warn!(
                    path = %db_path.display(),
                    error = %err,
                    "SQLite corruption detected; attempting playlist salvage and quarantine recovery"
                );
                Self::recover_corrupt_database(&db_path)?
            }
            Err(err) => return Err(err),
        };
        Ok(Self {
            db_path,
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    #[must_use]
    pub fn path(&self) -> &Path {
        &self.db_path
    }

    fn lock_conn(&self) -> MutexGuard<'_, Connection> {
        self.conn
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Execute a durable user-data mutation under `PRAGMA synchronous=FULL` so committed
    /// playlist changes survive OS crash / sudden power loss, then restore `NORMAL` for caches.
    fn with_full_sync<T, F>(&self, op: F) -> Result<T, PersistenceError>
    where
        F: FnOnce(&mut Connection) -> Result<T, PersistenceError>,
    {
        let mut conn = self.lock_conn();
        conn.execute_batch("PRAGMA synchronous=FULL;")?;
        let res = op(&mut conn);
        let _ = conn.execute_batch("PRAGMA synchronous=NORMAL;");
        res
    }

    /// Flush and truncate the SQLite WAL file into the main database on graceful exit or suspend.
    pub fn checkpoint(&self) -> Result<(), PersistenceError> {
        let conn = self.lock_conn();
        let _: (i64, i64, i64) = conn.query_row("PRAGMA wal_checkpoint(TRUNCATE);", [], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?))
        })?;
        Ok(())
    }

    fn ensure_schema(db_path: &Path) -> Result<Connection, PersistenceError> {
        let mut conn = open_configured_connection(db_path)?;
        conn.execute_batch(
            "PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL; PRAGMA foreign_keys=OFF;",
        )?;

        // Run a lightweight integrity/read probe against existing durable/cache schema so
        // corrupt pages in `sqlite_master` or table roots surface immediately here.
        let tx = conn.transaction()?;
        ensure_replaceable_table(
            &tx,
            "library_folders",
            CREATE_LIBRARY_FOLDERS_SQL,
            &["id", "path", "media_type"],
        )?;
        // Upgrade older cache table that constrained `path UNIQUE` instead of `UNIQUE(path, media_type)`
        // so one folder can hold both Video and Music entries without dropping Music records.
        if let Ok(ddl) = tx.query_row(
            "SELECT sql FROM sqlite_master WHERE type='table' AND name='library_folders';",
            [],
            |r| r.get::<_, String>(0),
        ) && !ddl
            .to_ascii_uppercase()
            .contains("UNIQUE(PATH, MEDIA_TYPE)")
        {
            tx.execute_batch("DROP TABLE IF EXISTS library_folders;")?;
            tx.execute_batch(CREATE_LIBRARY_FOLDERS_SQL)?;
        }
        ensure_replaceable_table(
            &tx,
            "media_records",
            CREATE_MEDIA_RECORDS_SQL,
            &[
                "path",
                "title",
                "media_type",
                "date_added",
                "duration_ms",
                "year",
                "artist",
                "album",
                "genre",
                "width",
                "height",
                "size_bytes",
            ],
        )?;
        ensure_replaceable_table(
            &tx,
            "playback_progress",
            CREATE_PLAYBACK_PROGRESS_SQL,
            &["location", "position_ms"],
        )?;
        ensure_replaceable_table(
            &tx,
            "recent_entries",
            CREATE_RECENT_ENTRIES_SQL,
            &[
                "id",
                "kind",
                "source_id",
                "title",
                "subtitle",
                "last_played",
                "duration_ms",
            ],
        )?;

        ensure_durable_schema(&tx)?;
        tx.execute_batch(CREATE_INDEXES_SQL)?;
        // Probe non-indexed table columns so corrupt B-tree table pages surface immediately
        // (COUNT(*) or indexed columns may only scan a covering index / autoindex).
        let _: i64 = tx.query_row("SELECT COUNT(size_bytes) FROM media_records;", [], |r| {
            r.get(0)
        })?;
        let _: i64 = tx.query_row("SELECT COUNT(display_name) FROM playlists;", [], |r| {
            r.get(0)
        })?;
        let _: i64 = tx.query_row("SELECT COUNT(path) FROM playlist_items;", [], |r| r.get(0))?;
        tx.commit()?;
        conn.execute_batch("PRAGMA foreign_keys=ON;")?;
        Ok(conn)
    }

    fn recover_corrupt_database(db_path: &Path) -> Result<Connection, PersistenceError> {
        let salvaged = try_salvage_playlists(db_path);
        quarantine_corrupt_database(db_path)?;

        let mut conn = open_configured_connection(db_path)?;
        conn.execute_batch(
            "PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL; PRAGMA foreign_keys=OFF;",
        )?;
        let tx = conn.transaction()?;
        tx.execute_batch(CREATE_LIBRARY_FOLDERS_SQL)?;
        tx.execute_batch(CREATE_MEDIA_RECORDS_SQL)?;
        tx.execute_batch(CREATE_PLAYBACK_PROGRESS_SQL)?;
        tx.execute_batch(CREATE_RECENT_ENTRIES_SQL)?;
        tx.execute_batch(CREATE_PLAYLISTS_SQL)?;
        tx.execute_batch(CREATE_PLAYLIST_ITEMS_SQL)?;
        tx.execute_batch(CREATE_INDEXES_SQL)?;
        tx.execute_batch(&format!(
            "PRAGMA user_version = {CURRENT_DURABLE_SCHEMA_VERSION};"
        ))?;

        if !salvaged.is_empty() {
            restore_playlists(&tx, &salvaged)?;
            info!(
                count = salvaged.len(),
                "restored salvaged playlists after database recovery"
            );
        }

        tx.commit()?;
        conn.execute_batch("PRAGMA foreign_keys=ON;")?;
        Ok(conn)
    }

    // ---- Playback Progress ---------------------------------------------------------------------

    pub fn replace_playback_progress(
        &self,
        snapshot: &[PlaybackProgressEntry],
    ) -> Result<(), PersistenceError> {
        let mut conn = self.lock_conn();
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM playback_progress;", [])?;
        {
            let mut stmt = tx.prepare_cached(
                "INSERT INTO playback_progress (location, position_ms) VALUES (?1, ?2);",
            )?;
            for item in snapshot {
                stmt.execute(params![item.location, item.position_ms])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn load_playback_progress(&self) -> Result<Vec<PlaybackProgressEntry>, PersistenceError> {
        let conn = self.lock_conn();
        let mut stmt = conn.prepare_cached(
            "SELECT location, position_ms FROM playback_progress ORDER BY rowid ASC;",
        )?;
        let rows = stmt
            .query_map([], |row| {
                Ok(PlaybackProgressEntry {
                    location: row.get(0)?,
                    position_ms: row.get(1)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    // ---- Durable Playlists ---------------------------------------------------------------------

    pub fn save_playlist(&self, playlist: &PlaylistRecord) -> Result<(), PersistenceError> {
        self.with_full_sync(|conn| {
            let tx = conn.transaction()?;
            tx.execute(
                "INSERT OR REPLACE INTO playlists (id, display_name, last_updated) VALUES (?1, ?2, ?3);",
                params![
                    playlist.id,
                    playlist.display_name,
                    playlist.last_updated_unix_ms
                ],
            )?;
            tx.execute(
                "DELETE FROM playlist_items WHERE playlist_id = ?1;",
                params![playlist.id],
            )?;
            {
                let mut stmt = tx.prepare_cached(
                    "INSERT INTO playlist_items (playlist_id, path, sort_order) VALUES (?1, ?2, ?3);",
                )?;
                for (idx, item) in playlist.items.iter().enumerate() {
                    stmt.execute(params![playlist.id, item.path, idx as i64])?;
                }
            }
            tx.commit()?;
            Ok(())
        })
    }

    pub fn load_playlist(&self, id: &str) -> Result<Option<PlaylistRecord>, PersistenceError> {
        let conn = self.lock_conn();
        let header: Option<(String, String, i64)> = {
            let mut stmt = conn.prepare_cached(
                "SELECT id, display_name, last_updated FROM playlists WHERE id = ?1;",
            )?;
            let mut rows = stmt.query(params![id])?;
            match rows.next()? {
                Some(row) => Some((row.get(0)?, row.get(1)?, row.get(2)?)),
                None => None,
            }
        };
        let Some((pid, display_name, last_updated_unix_ms)) = header else {
            return Ok(None);
        };
        let items = read_playlist_items(&conn, &pid)?;
        Ok(Some(PlaylistRecord {
            id: pid,
            display_name,
            last_updated_unix_ms,
            items,
        }))
    }

    pub fn list_playlists(&self) -> Result<Vec<PlaylistRecord>, PersistenceError> {
        let conn = self.lock_conn();
        let headers: Vec<(String, String, i64)> = {
            let mut stmt = conn.prepare_cached(
                "SELECT id, display_name, last_updated FROM playlists ORDER BY last_updated DESC;",
            )?;
            let mapped = stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?;
            mapped.collect::<Result<Vec<_>, _>>()?
        };
        if headers.is_empty() {
            return Ok(Vec::new());
        }

        // Single batch query for all playlist items (eliminates N+1 queries!).
        let mut items_by_playlist: HashMap<String, Vec<MediaRecord>> =
            HashMap::with_capacity(headers.len());
        {
            let mut stmt = conn.prepare_cached(SELECT_ALL_PLAYLIST_ITEMS_WITH_METADATA_SQL)?;
            let mut rows = stmt.query([])?;
            while let Some(row) = rows.next()? {
                let playlist_id: String = row.get(0)?;
                let path: String = row.get(1)?;
                let fallback_title = display_title_from_location(&path);
                let rec = MediaRecord {
                    path,
                    title: row
                        .get::<_, Option<String>>(2)?
                        .filter(|s| !s.is_empty())
                        .unwrap_or(fallback_title),
                    media_kind: MediaKind::from_i32(row.get::<_, Option<i32>>(3)?.unwrap_or(0)),
                    date_added_unix_ms: row.get::<_, Option<i64>>(4)?.unwrap_or(0),
                    duration_ms: row.get::<_, Option<i64>>(5)?.unwrap_or(0),
                    year: row.get::<_, Option<i64>>(6)?.unwrap_or(0) as u32,
                    artist: row.get::<_, Option<String>>(7)?.unwrap_or_default(),
                    album: row.get::<_, Option<String>>(8)?.unwrap_or_default(),
                    genre: row.get::<_, Option<String>>(9)?.unwrap_or_default(),
                    width: row.get::<_, Option<i64>>(10)?.unwrap_or(0) as u32,
                    height: row.get::<_, Option<i64>>(11)?.unwrap_or(0) as u32,
                    size_bytes: row.get::<_, Option<i64>>(12)?.unwrap_or(0) as u64,
                };
                items_by_playlist.entry(playlist_id).or_default().push(rec);
            }
        }

        let mut out = Vec::with_capacity(headers.len());
        for (id, display_name, last_updated_unix_ms) in headers {
            let items = items_by_playlist.remove(&id).unwrap_or_default();
            out.push(PlaylistRecord {
                id,
                display_name,
                last_updated_unix_ms,
                items,
            });
        }
        Ok(out)
    }

    pub fn delete_playlist(&self, id: &str) -> Result<(), PersistenceError> {
        self.with_full_sync(|conn| {
            conn.execute("DELETE FROM playlists WHERE id = ?1;", params![id])?;
            Ok(())
        })
    }

    pub fn rename_playlist(&self, id: &str, new_name: &str) -> Result<bool, PersistenceError> {
        let trimmed = new_name.trim();
        if trimmed.is_empty() {
            return Ok(false);
        }
        self.with_full_sync(|conn| {
            let updated = conn.execute(
                "UPDATE playlists SET display_name = ?1, last_updated = ?2 WHERE id = ?3;",
                params![trimmed, now_unix_ms(), id],
            )?;
            Ok(updated > 0)
        })
    }

    // ---- Recent Media Entries (capped at 100) --------------------------------------------------

    pub fn upsert_recent_entry(
        &self,
        entry: &RecentEntry,
        replace_entry_id: Option<&str>,
        max_entries: usize,
    ) -> Result<(), PersistenceError> {
        let mut conn = self.lock_conn();
        let tx = conn.transaction()?;

        if let Some(replace_id) = replace_entry_id
            && !replace_id.is_empty()
            && replace_id != entry.id
        {
            tx.execute(
                "DELETE FROM recent_entries WHERE id = ?1;",
                params![replace_id],
            )?;
        }

        let dur_ms = entry
            .duration_ms
            .max(entry.media_record.as_ref().map_or(0, |r| r.duration_ms));
        tx.execute(
            "INSERT INTO recent_entries (id, kind, source_id, title, subtitle, last_played, duration_ms)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT(id) DO UPDATE SET
               kind = excluded.kind,
               source_id = excluded.source_id,
               title = excluded.title,
               subtitle = excluded.subtitle,
               last_played = excluded.last_played,
               duration_ms = CASE WHEN excluded.duration_ms > 0 THEN excluded.duration_ms ELSE recent_entries.duration_ms END;",
            params![
                entry.id,
                entry.kind as i32,
                entry.source_id,
                entry.title,
                entry.subtitle,
                entry.last_played_unix_ms,
                dur_ms,
            ],
        )?;

        if max_entries > 0 {
            tx.execute(
                "DELETE FROM recent_entries
                 WHERE id NOT IN (
                     SELECT id FROM recent_entries
                     ORDER BY last_played DESC
                     LIMIT ?1
                 );",
                params![max_entries as i64],
            )?;
        }

        tx.commit()?;
        Ok(())
    }

    pub fn load_recent_entries(
        &self,
        max_entries: usize,
    ) -> Result<Vec<RecentEntry>, PersistenceError> {
        let conn = self.lock_conn();
        let mut stmt = conn.prepare_cached(SELECT_RECENT_WITH_METADATA_SQL)?;
        let rows = stmt
            .query_map(
                params![RecentKind::SingleMedia as i32, max_entries as i64],
                |row| {
                    let title: String = row.get(3)?;
                    let media_path: Option<String> = row.get(6)?;
                    let media_record = media_path.map(|path| MediaRecord {
                        path,
                        title: row
                            .get::<_, Option<String>>(7)
                            .ok()
                            .flatten()
                            .unwrap_or_else(|| title.clone()),
                        media_kind: MediaKind::from_i32(
                            row.get::<_, Option<i32>>(8).ok().flatten().unwrap_or(0),
                        ),
                        date_added_unix_ms: row
                            .get::<_, Option<i64>>(9)
                            .ok()
                            .flatten()
                            .unwrap_or(0),
                        duration_ms: row.get::<_, Option<i64>>(10).ok().flatten().unwrap_or(0),
                        year: row.get::<_, Option<i64>>(11).ok().flatten().unwrap_or(0) as u32,
                        artist: row
                            .get::<_, Option<String>>(12)
                            .ok()
                            .flatten()
                            .unwrap_or_default(),
                        album: row
                            .get::<_, Option<String>>(13)
                            .ok()
                            .flatten()
                            .unwrap_or_default(),
                        genre: row
                            .get::<_, Option<String>>(14)
                            .ok()
                            .flatten()
                            .unwrap_or_default(),
                        width: row.get::<_, Option<i64>>(15).ok().flatten().unwrap_or(0) as u32,
                        height: row.get::<_, Option<i64>>(16).ok().flatten().unwrap_or(0) as u32,
                        size_bytes: row.get::<_, Option<i64>>(17).ok().flatten().unwrap_or(0)
                            as u64,
                    });
                    let recent_dur = row.get::<_, Option<i64>>(19).ok().flatten().unwrap_or(0);
                    let rec_dur = media_record.as_ref().map_or(0, |r| r.duration_ms);
                    Ok(RecentEntry {
                        id: row.get(0)?,
                        kind: RecentKind::from_i32(row.get(1)?),
                        source_id: row.get(2)?,
                        title,
                        subtitle: row.get(4)?,
                        last_played_unix_ms: row.get(5)?,
                        media_record,
                        duration_ms: recent_dur.max(rec_dur),
                        resume_position_ms: row
                            .get::<_, Option<i64>>(18)
                            .ok()
                            .flatten()
                            .unwrap_or(0),
                    })
                },
            )?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn delete_recent_entry(&self, id: &str) -> Result<(), PersistenceError> {
        let conn = self.lock_conn();
        conn.execute("DELETE FROM recent_entries WHERE id = ?1;", params![id])?;
        Ok(())
    }

    pub fn clear_recent_entries(&self) -> Result<(), PersistenceError> {
        let conn = self.lock_conn();
        conn.execute("DELETE FROM recent_entries;", [])?;
        Ok(())
    }

    // ---- Rebuildable Library Cache (Full-Type Replacement per ADR-0001) ------------------------

    pub fn save_library_cache(
        &self,
        media_kind: MediaKind,
        folders: &[String],
        records: &[MediaRecord],
    ) -> Result<(), PersistenceError> {
        let mut conn = self.lock_conn();
        let tx = conn.transaction()?;

        tx.execute(
            "DELETE FROM library_folders WHERE media_type = ?1;",
            params![media_kind as i32],
        )?;
        {
            let mut stmt = tx.prepare_cached(
                "INSERT OR IGNORE INTO library_folders (path, media_type) VALUES (?1, ?2);",
            )?;
            for folder in folders {
                stmt.execute(params![folder, media_kind as i32])?;
            }
        }

        tx.execute(
            "DELETE FROM media_records WHERE media_type = ?1;",
            params![media_kind as i32],
        )?;
        {
            let mut stmt = tx.prepare_cached(
                "INSERT OR REPLACE INTO media_records
                 (path, title, media_type, date_added, duration_ms, year, artist, album, genre, width, height, size_bytes)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12);",
            )?;
            for rec in records {
                stmt.execute(params![
                    rec.path,
                    rec.title,
                    media_kind as i32,
                    rec.date_added_unix_ms,
                    rec.duration_ms,
                    rec.year as i64,
                    rec.artist,
                    rec.album,
                    rec.genre,
                    rec.width as i64,
                    rec.height as i64,
                    rec.size_bytes as i64,
                ])?;
            }
        }

        tx.commit()?;
        Ok(())
    }

    pub fn load_library_cache(
        &self,
        media_kind: MediaKind,
    ) -> Result<LibraryCacheSnapshot, PersistenceError> {
        let conn = self.lock_conn();
        let folder_paths = {
            let mut f_stmt = conn.prepare_cached(
                "SELECT path FROM library_folders WHERE media_type = ?1 ORDER BY path ASC;",
            )?;
            let mapped = f_stmt.query_map(params![media_kind as i32], |r| r.get(0))?;
            mapped.collect::<Result<Vec<String>, _>>()?
        };

        let records = {
            let mut r_stmt = conn.prepare_cached(
                "SELECT path, title, media_type, date_added, duration_ms, year, artist, album, genre, width, height, size_bytes
                 FROM media_records WHERE media_type = ?1 ORDER BY title COLLATE NOCASE ASC;",
            )?;
            let mapped = r_stmt.query_map(params![media_kind as i32], row_to_media_record)?;
            mapped.collect::<Result<Vec<_>, _>>()?
        };

        Ok(LibraryCacheSnapshot {
            folder_paths,
            records,
        })
    }

    pub fn search_library(
        &self,
        query: &str,
        limit: usize,
    ) -> Result<Vec<MediaRecord>, PersistenceError> {
        let q = query.trim();
        if q.is_empty() {
            return Ok(Vec::new());
        }
        let pattern = format!("%{}%", q.replace('%', "\\%").replace('_', "\\_"));
        let conn = self.lock_conn();
        let mut stmt = conn.prepare_cached(
            "SELECT path, title, media_type, date_added, duration_ms, year, artist, album, genre, width, height, size_bytes
             FROM media_records
             WHERE title LIKE ?1 ESCAPE '\\' OR path LIKE ?1 ESCAPE '\\' OR artist LIKE ?1 ESCAPE '\\' OR album LIKE ?1 ESCAPE '\\'
             ORDER BY title COLLATE NOCASE ASC
             LIMIT ?2;",
        )?;
        let rows = stmt
            .query_map(params![pattern, limit as i64], row_to_media_record)?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }
}

fn open_configured_connection(path: &Path) -> Result<Connection, PersistenceError> {
    let conn = Connection::open(path)?;
    conn.busy_timeout(Duration::from_secs(5))?;
    conn.execute_batch("PRAGMA foreign_keys=ON;")?;
    Ok(conn)
}

fn is_database_corrupt(err: &rusqlite::Error) -> bool {
    match err {
        rusqlite::Error::SqliteFailure(ffi_err, _) => {
            matches!(
                ffi_err.code,
                ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase
            )
        }
        _ => false,
    }
}

fn ensure_replaceable_table(
    conn: &Connection,
    table_name: &str,
    create_sql: &str,
    expected_columns: &[&str],
) -> Result<(), PersistenceError> {
    let actual = read_table_columns(conn, table_name)?;
    if actual.is_empty() {
        conn.execute_batch(create_sql)?;
        return Ok(());
    }
    let expected: HashSet<String> = expected_columns
        .iter()
        .map(|s| s.to_ascii_lowercase())
        .collect();
    if actual != expected {
        warn!(
            table = table_name,
            "cache table schema drift detected; rebuilding cache table"
        );
        conn.execute_batch(&format!("DROP TABLE IF EXISTS {table_name};"))?;
        conn.execute_batch(create_sql)?;
    }
    Ok(())
}

fn read_table_columns(
    conn: &Connection,
    table_name: &str,
) -> Result<HashSet<String>, PersistenceError> {
    let mut stmt = conn.prepare(&format!("PRAGMA table_info({table_name});"))?;
    let cols = stmt
        .query_map([], |row| row.get::<_, String>(1))?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(cols.into_iter().map(|c| c.to_ascii_lowercase()).collect())
}

fn ensure_durable_schema(conn: &Connection) -> Result<(), PersistenceError> {
    conn.execute_batch(CREATE_PLAYLISTS_SQL)?;
    conn.execute_batch(CREATE_PLAYLIST_ITEMS_SQL)?;

    let current_version: i32 = conn.query_row("PRAGMA user_version;", [], |r| r.get(0))?;
    if current_version < CURRENT_DURABLE_SCHEMA_VERSION {
        // Sequential non-destructive migrations go here (ALTER TABLE / copy-rename only).
        conn.execute_batch(&format!(
            "PRAGMA user_version = {CURRENT_DURABLE_SCHEMA_VERSION};"
        ))?;
    } else if current_version > CURRENT_DURABLE_SCHEMA_VERSION {
        warn!(
            actual = current_version,
            supported = CURRENT_DURABLE_SCHEMA_VERSION,
            "database schema version is newer than supported; leaving durable tables untouched"
        );
    }
    Ok(())
}

/// Best-effort read-only row-by-row salvage of `playlists` and `playlist_items` from a corrupt DB,
/// tolerating corrupt leaf pages, missing/corrupt timestamps, and damaged individual rows.
fn try_salvage_playlists(db_path: &Path) -> Vec<PlaylistRecord> {
    if !db_path.is_file() {
        return Vec::new();
    }
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let Ok(conn) = Connection::open_with_flags(db_path, flags) else {
        return Vec::new();
    };

    let mut playlists: Vec<PlaylistRecord> = Vec::new();
    let mut index_by_id: HashMap<String, usize> = HashMap::new();

    if let Ok(mut stmt) = conn.prepare("SELECT id, display_name, last_updated FROM playlists;")
        && let Ok(mut rows) = stmt.query([])
    {
        while let Ok(Some(row)) = rows.next() {
            let Ok(id) = row.get::<_, String>(0) else {
                continue;
            };
            if id.trim().is_empty() || index_by_id.contains_key(&id) {
                continue;
            }
            let display_name = row
                .get::<_, String>(1)
                .ok()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| id.clone());
            let last_updated_unix_ms = row
                .get::<_, i64>(2)
                .ok()
                .filter(|&ts| ts >= 0)
                .unwrap_or_else(now_unix_ms);

            let idx = playlists.len();
            index_by_id.insert(id.clone(), idx);
            playlists.push(PlaylistRecord {
                id,
                display_name,
                last_updated_unix_ms,
                items: Vec::new(),
            });
        }
    }

    if index_by_id.is_empty() {
        return playlists;
    }

    let mut items_by_playlist: HashMap<String, Vec<(String, i64, i64)>> = HashMap::new();
    if let Ok(mut stmt) =
        conn.prepare("SELECT playlist_id, path, sort_order, id FROM playlist_items;")
        && let Ok(mut rows) = stmt.query([])
    {
        while let Ok(Some(row)) = rows.next() {
            let (Ok(pid), Ok(path)) = (row.get::<_, String>(0), row.get::<_, String>(1)) else {
                continue;
            };
            if pid.trim().is_empty() || path.trim().is_empty() || !index_by_id.contains_key(&pid) {
                continue;
            }
            let sort_order = row.get::<_, i64>(2).unwrap_or(i64::MAX);
            let row_id = row.get::<_, i64>(3).unwrap_or(i64::MAX);
            items_by_playlist
                .entry(pid)
                .or_default()
                .push((path, sort_order, row_id));
        }
    }

    for (pid, mut items) in items_by_playlist {
        items.sort_by_key(|(_, sort_order, row_id)| (*sort_order, *row_id));
        if let Some(&idx) = index_by_id.get(&pid) {
            playlists[idx].items = items
                .into_iter()
                .map(|(path, _, _)| MediaRecord::minimal(path, MediaKind::Unknown))
                .collect();
        }
    }

    playlists
}

fn restore_playlists(
    conn: &Connection,
    playlists: &[PlaylistRecord],
) -> Result<(), PersistenceError> {
    let mut upsert_pl = conn.prepare(
        "INSERT OR REPLACE INTO playlists (id, display_name, last_updated) VALUES (?1, ?2, ?3);",
    )?;
    let mut insert_item = conn.prepare(
        "INSERT INTO playlist_items (playlist_id, path, sort_order) VALUES (?1, ?2, ?3);",
    )?;
    for pl in playlists {
        upsert_pl.execute(params![pl.id, pl.display_name, pl.last_updated_unix_ms])?;
        for (i, item) in pl.items.iter().enumerate() {
            insert_item.execute(params![pl.id, item.path, i as i64])?;
        }
    }
    Ok(())
}

fn quarantine_corrupt_database(db_path: &Path) -> Result<(), PersistenceError> {
    if db_path.exists() {
        let mut corrupt_os = db_path.as_os_str().to_os_string();
        corrupt_os.push(".corrupt");
        let corrupt_path = PathBuf::from(corrupt_os);

        // Attempt primary `.corrupt` destination; preserve existing read-only backups by
        // falling back to a timestamped `.corrupt.<nanos>` path (matches Screenbox contract).
        let existing_readonly = std::fs::metadata(&corrupt_path)
            .map(|m| m.permissions().readonly())
            .unwrap_or(false);
        let move_ok = if existing_readonly {
            false
        } else if corrupt_path.exists() {
            std::fs::remove_file(&corrupt_path)
                .and_then(|()| std::fs::rename(db_path, &corrupt_path))
                .is_ok()
        } else {
            std::fs::rename(db_path, &corrupt_path).is_ok()
        };

        if !move_ok {
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos();
            let mut fallback_os = db_path.as_os_str().to_os_string();
            fallback_os.push(format!(".corrupt.{nanos}"));
            let fallback_path = PathBuf::from(fallback_os);
            std::fs::rename(db_path, &fallback_path)?;
        }
    }

    for suffix in ["-wal", "-shm"] {
        let mut sidecar = db_path.as_os_str().to_os_string();
        sidecar.push(suffix);
        let sidecar_path = PathBuf::from(sidecar);
        if sidecar_path.exists() {
            let _ = std::fs::remove_file(sidecar_path);
        }
    }

    Ok(())
}

fn read_playlist_items(
    conn: &Connection,
    playlist_id: &str,
) -> Result<Vec<MediaRecord>, PersistenceError> {
    let mut stmt = conn.prepare(SELECT_PLAYLIST_ITEMS_WITH_METADATA_SQL)?;
    let rows = stmt
        .query_map(params![playlist_id], |row| {
            let path: String = row.get(0)?;
            let fallback_title = display_title_from_location(&path);
            Ok(MediaRecord {
                path,
                title: row
                    .get::<_, Option<String>>(1)?
                    .filter(|s| !s.is_empty())
                    .unwrap_or(fallback_title),
                media_kind: MediaKind::from_i32(row.get::<_, Option<i32>>(2)?.unwrap_or(0)),
                date_added_unix_ms: row.get::<_, Option<i64>>(3)?.unwrap_or(0),
                duration_ms: row.get::<_, Option<i64>>(4)?.unwrap_or(0),
                year: row.get::<_, Option<i64>>(5)?.unwrap_or(0) as u32,
                artist: row.get::<_, Option<String>>(6)?.unwrap_or_default(),
                album: row.get::<_, Option<String>>(7)?.unwrap_or_default(),
                genre: row.get::<_, Option<String>>(8)?.unwrap_or_default(),
                width: row.get::<_, Option<i64>>(9)?.unwrap_or(0) as u32,
                height: row.get::<_, Option<i64>>(10)?.unwrap_or(0) as u32,
                size_bytes: row.get::<_, Option<i64>>(11)?.unwrap_or(0) as u64,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

fn row_to_media_record(row: &rusqlite::Row<'_>) -> rusqlite::Result<MediaRecord> {
    let path: String = row.get(0)?;
    let fallback = display_title_from_location(&path);
    Ok(MediaRecord {
        path,
        title: row
            .get::<_, Option<String>>(1)?
            .filter(|s| !s.is_empty())
            .unwrap_or(fallback),
        media_kind: MediaKind::from_i32(row.get::<_, Option<i32>>(2)?.unwrap_or(0)),
        date_added_unix_ms: row.get::<_, Option<i64>>(3)?.unwrap_or(0),
        duration_ms: row.get::<_, Option<i64>>(4)?.unwrap_or(0),
        year: row.get::<_, Option<i64>>(5)?.unwrap_or(0) as u32,
        artist: row.get::<_, Option<String>>(6)?.unwrap_or_default(),
        album: row.get::<_, Option<String>>(7)?.unwrap_or_default(),
        genre: row.get::<_, Option<String>>(8)?.unwrap_or_default(),
        width: row.get::<_, Option<i64>>(9)?.unwrap_or(0) as u32,
        height: row.get::<_, Option<i64>>(10)?.unwrap_or(0) as u32,
        size_bytes: row.get::<_, Option<i64>>(11)?.unwrap_or(0) as u64,
    })
}

#[must_use]
pub fn now_unix_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}

const CREATE_LIBRARY_FOLDERS_SQL: &str = r#"
CREATE TABLE IF NOT EXISTS library_folders (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    path       TEXT    NOT NULL,
    media_type INTEGER NOT NULL,
    UNIQUE(path, media_type)
);
"#;

const CREATE_MEDIA_RECORDS_SQL: &str = r#"
CREATE TABLE IF NOT EXISTS media_records (
    path        TEXT PRIMARY KEY,
    title       TEXT,
    media_type  INTEGER,
    date_added  INTEGER,
    duration_ms INTEGER,
    year        INTEGER,
    artist      TEXT,
    album       TEXT,
    genre       TEXT,
    width       INTEGER,
    height      INTEGER,
    size_bytes  INTEGER
);
"#;

const CREATE_PLAYBACK_PROGRESS_SQL: &str = r#"
CREATE TABLE IF NOT EXISTS playback_progress (
    location    TEXT    PRIMARY KEY,
    position_ms INTEGER NOT NULL
);
"#;

const CREATE_RECENT_ENTRIES_SQL: &str = r#"
CREATE TABLE IF NOT EXISTS recent_entries (
    id          TEXT    PRIMARY KEY,
    kind        INTEGER NOT NULL,
    source_id   TEXT    NOT NULL,
    title       TEXT    NOT NULL,
    subtitle    TEXT,
    last_played INTEGER NOT NULL,
    duration_ms INTEGER NOT NULL DEFAULT 0
);
"#;

const CREATE_PLAYLISTS_SQL: &str = r#"
CREATE TABLE IF NOT EXISTS playlists (
    id           TEXT PRIMARY KEY,
    display_name TEXT    NOT NULL,
    last_updated INTEGER NOT NULL
);
"#;

const CREATE_PLAYLIST_ITEMS_SQL: &str = r#"
CREATE TABLE IF NOT EXISTS playlist_items (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    playlist_id TEXT    NOT NULL REFERENCES playlists(id) ON DELETE CASCADE,
    path        TEXT    NOT NULL,
    sort_order  INTEGER NOT NULL
);
"#;

const CREATE_INDEXES_SQL: &str = r#"
CREATE INDEX IF NOT EXISTS idx_playlist_items_playlist_order
    ON playlist_items (playlist_id, sort_order, id);
CREATE INDEX IF NOT EXISTS idx_recent_entries_last_played
    ON recent_entries (last_played DESC);
CREATE INDEX IF NOT EXISTS idx_media_records_type_title
    ON media_records (media_type, title COLLATE NOCASE);
"#;

const SELECT_PLAYLIST_ITEMS_WITH_METADATA_SQL: &str = r#"
SELECT pi.path,
       mr.title, mr.media_type, mr.date_added, mr.duration_ms, mr.year,
       mr.artist, mr.album, mr.genre, mr.width, mr.height, mr.size_bytes
FROM playlist_items pi
LEFT JOIN media_records mr ON mr.path = pi.path
WHERE pi.playlist_id = ?1
ORDER BY pi.sort_order, pi.id;
"#;

const SELECT_ALL_PLAYLIST_ITEMS_WITH_METADATA_SQL: &str = r#"
SELECT pi.playlist_id, pi.path,
       mr.title, mr.media_type, mr.date_added, mr.duration_ms, mr.year,
       mr.artist, mr.album, mr.genre, mr.width, mr.height, mr.size_bytes
FROM playlist_items pi
LEFT JOIN media_records mr ON mr.path = pi.path
ORDER BY pi.playlist_id, pi.sort_order, pi.id;
"#;

const SELECT_RECENT_WITH_METADATA_SQL: &str = r#"
SELECT re.id, re.kind, re.source_id, re.title, re.subtitle, re.last_played,
       mr.path, mr.title, mr.media_type, mr.date_added, mr.duration_ms, mr.year,
       mr.artist, mr.album, mr.genre, mr.width, mr.height, mr.size_bytes,
       pp.position_ms, re.duration_ms
FROM recent_entries re
LEFT JOIN media_records mr ON re.kind = ?1 AND mr.path = re.source_id
LEFT JOIN playback_progress pp ON lower(pp.location) = lower(re.source_id)
ORDER BY re.last_played DESC
LIMIT ?2;
"#;

#[cfg(test)]
mod tests {
    use tempfile::tempdir;

    use super::*;

    #[test]
    fn initializes_all_tables_and_roundtrips_progress_playlists_recent_library() {
        let dir = tempdir().unwrap();
        let db = CineveilDb::open_in_folder(dir.path()).unwrap();

        // Playback progress
        let prog = vec![
            PlaybackProgressEntry {
                location: r"C:\Vid\a.mkv".to_owned(),
                position_ms: 42_000,
            },
            PlaybackProgressEntry {
                location: r"C:\Vid\b.mp4".to_owned(),
                position_ms: 91_000,
            },
        ];
        db.replace_playback_progress(&prog).unwrap();
        assert_eq!(db.load_playback_progress().unwrap(), prog);

        // Library cache + search
        let rec = MediaRecord {
            path: r"C:\Vid\a.mkv".to_owned(),
            title: "Midnight Harbor".to_owned(),
            media_kind: MediaKind::Video,
            date_added_unix_ms: 1_700_000_000_000,
            duration_ms: 5_400_000,
            year: 2026,
            artist: String::new(),
            album: String::new(),
            genre: "Sci-Fi".to_owned(),
            width: 3840,
            height: 2160,
            size_bytes: 4_000_000_000,
        };
        db.save_library_cache(
            MediaKind::Video,
            &[r"C:\Vid".to_owned()],
            std::slice::from_ref(&rec),
        )
        .unwrap();
        let cache = db.load_library_cache(MediaKind::Video).unwrap();
        assert_eq!(cache.folder_paths, vec![r"C:\Vid"]);
        assert_eq!(cache.records, vec![rec]);
        assert_eq!(db.search_library("harbor", 10).unwrap().len(), 1);

        // Playlists preserve order and duplicate tracks
        let pl = PlaylistRecord {
            id: "pl_fav".to_owned(),
            display_name: "Evening Cinema".to_owned(),
            last_updated_unix_ms: 1_700_000_010_000,
            items: vec![
                MediaRecord::minimal(r"C:\Vid\a.mkv", MediaKind::Video),
                MediaRecord::minimal(r"C:\Vid\b.mp4", MediaKind::Video),
                MediaRecord::minimal(r"C:\Vid\a.mkv", MediaKind::Video),
            ],
        };
        db.save_playlist(&pl).unwrap();
        let loaded = db.load_playlist("pl_fav").unwrap().unwrap();
        assert_eq!(loaded.items.len(), 3);
        assert_eq!(loaded.items[0].title, "Midnight Harbor"); // Joined from media_records!
        assert_eq!(loaded.items[2].path, r"C:\Vid\a.mkv");

        // Recent pruning at max 100
        for i in 0..110 {
            let entry = RecentEntry {
                id: format!("0|c:\\vid\\clip_{i}.mp4"),
                kind: RecentKind::SingleMedia,
                source_id: format!(r"C:\Vid\clip_{i}.mp4"),
                title: format!("Clip {i}"),
                subtitle: None,
                last_played_unix_ms: 1_000 + i as i64,
                media_record: None,
                duration_ms: 0,
                resume_position_ms: 0,
            };
            db.upsert_recent_entry(&entry, None, MAX_RECENT_ENTRIES)
                .unwrap();
        }
        let recent = db.load_recent_entries(MAX_RECENT_ENTRIES).unwrap();
        assert_eq!(recent.len(), 100);
        assert_eq!(recent[0].title, "Clip 109");
        assert_eq!(recent[99].title, "Clip 10");

        // Playlist rename persists cleanly
        assert!(db.rename_playlist("pl_fav", "Late Night Cinema").unwrap());
        let renamed = db.load_playlist("pl_fav").unwrap().unwrap();
        assert_eq!(renamed.display_name, "Late Night Cinema");

        // Recent entry joins persisted duration + playback_progress resume position
        let mut dur_rec = MediaRecord::minimal(r"C:\Vid\a.mkv", MediaKind::Video);
        dur_rec.duration_ms = 5_400_000;
        let single_recent = RecentEntry {
            id: "0|c:\\vid\\a.mkv".to_owned(),
            kind: RecentKind::SingleMedia,
            source_id: r"C:\Vid\a.mkv".to_owned(),
            title: "Midnight Harbor".to_owned(),
            subtitle: None,
            last_played_unix_ms: 99_999,
            media_record: Some(dur_rec),
            duration_ms: 5_400_000,
            resume_position_ms: 0,
        };
        db.upsert_recent_entry(&single_recent, None, MAX_RECENT_ENTRIES)
            .unwrap();
        let refreshed = db.load_recent_entries(5).unwrap();
        assert_eq!(refreshed[0].source_id, r"C:\Vid\a.mkv");
        assert_eq!(refreshed[0].resume_position_ms, 42_000);
        assert_eq!(refreshed[0].duration_ms, 5_400_000);
    }

    #[test]
    fn cache_schema_drift_rebuilds_cache_without_touching_durable_playlists() {
        let dir = tempdir().unwrap();
        let db = CineveilDb::open_in_folder(dir.path()).unwrap();
        let pl = PlaylistRecord {
            id: "pl_keep".to_owned(),
            display_name: "Must Survive Drift".to_owned(),
            last_updated_unix_ms: 1_700_000_000_000,
            items: vec![MediaRecord::minimal(r"C:\Vid\keep.mkv", MediaKind::Video)],
        };
        db.save_playlist(&pl).unwrap();

        // Simulate cache schema drift on `media_records`
        {
            let conn = Connection::open(db.path()).unwrap();
            conn.execute_batch(
                "DROP TABLE media_records; CREATE TABLE media_records (path TEXT PRIMARY KEY, legacy_col TEXT);",
            )
            .unwrap();
        }

        // Reopen -> cache rebuilt, durable playlist intact!
        let db2 = CineveilDb::open_in_folder(dir.path()).unwrap();
        let loaded = db2.load_playlist("pl_keep").unwrap().unwrap();
        assert_eq!(loaded.display_name, "Must Survive Drift");
        assert_eq!(loaded.items.len(), 1);
    }

    #[test]
    fn corrupt_non_sqlite_and_readonly_backup_uses_timestamped_fallback() {
        let dir = tempdir().unwrap();
        let db_path = dir.path().join(DB_FILE_NAME);
        let corrupt_backup = dir.path().join(format!("{DB_FILE_NAME}.corrupt"));

        std::fs::write(&db_path, b"not a valid sqlite database").unwrap();
        std::fs::write(&corrupt_backup, b"existing backup").unwrap();

        let mut perms = std::fs::metadata(&corrupt_backup).unwrap().permissions();
        perms.set_readonly(true);
        std::fs::set_permissions(&corrupt_backup, perms).unwrap();

        let db = CineveilDb::open_in_folder(dir.path()).unwrap();
        // Existing read-only backup preserved verbatim
        assert_eq!(std::fs::read(&corrupt_backup).unwrap(), b"existing backup");
        // Fallback `.corrupt.<ts>` created
        let fallbacks: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| {
                let n = e.file_name().to_string_lossy().into_owned();
                n.starts_with("cineveil.db.corrupt.") && n != "cineveil.db.corrupt"
            })
            .collect();
        assert_eq!(fallbacks.len(), 1);

        // Fresh DB works cleanly
        let pl = PlaylistRecord {
            id: "pl_fresh".to_owned(),
            display_name: "Recovered".to_owned(),
            last_updated_unix_ms: 1_700_000_000_000,
            items: vec![MediaRecord::minimal(r"C:\a.mp4", MediaKind::Video)],
        };
        db.save_playlist(&pl).unwrap();
        assert_eq!(
            db.load_playlist("pl_fresh").unwrap().unwrap().items.len(),
            1
        );

        // Clean up readonly bit for tempdir removal on Windows
        let mut perms = std::fs::metadata(&corrupt_backup).unwrap().permissions();
        #[expect(
            clippy::permissions_set_readonly_false,
            reason = "Windows test fixture cleanup"
        )]
        perms.set_readonly(false);
        std::fs::set_permissions(&corrupt_backup, perms).unwrap();
    }

    #[test]
    fn partially_corrupt_database_salvages_playlists_order_duplicates_and_bad_timestamp() {
        let dir = tempdir().unwrap();
        let db = CineveilDb::open_in_folder(dir.path()).unwrap();

        db.save_playlist(&PlaylistRecord {
            id: "pl_valid".to_owned(),
            display_name: "Favorites Mix".to_owned(),
            last_updated_unix_ms: 1_768_473_000_000,
            items: vec![
                MediaRecord::minimal(r"C:\Media\track_b.mp3", MediaKind::Music),
                MediaRecord::minimal(r"C:\Media\track_a.mp3", MediaKind::Music),
                MediaRecord::minimal(r"C:\Media\track_b.mp3", MediaKind::Music),
            ],
        })
        .unwrap();
        db.save_playlist(&PlaylistRecord {
            id: "pl_bad_ts".to_owned(),
            display_name: "Damaged Timestamp".to_owned(),
            last_updated_unix_ms: 1_768_473_000_000,
            items: vec![MediaRecord::minimal(
                r"C:\Media\track_c.mp3",
                MediaKind::Music,
            )],
        })
        .unwrap();

        let db_path = db.path().to_path_buf();
        drop(db);

        let (page_size, media_root_page): (usize, usize) = {
            let conn = Connection::open(&db_path).unwrap();
            conn.execute_batch("PRAGMA journal_mode=DELETE;").unwrap();
            conn.execute(
                "UPDATE playlists SET last_updated = -1 WHERE id = 'pl_bad_ts';",
                [],
            )
            .unwrap();
            let payload = "x".repeat(1000);
            for i in 0..30 {
                conn.execute(
                    "INSERT INTO media_records (path, title, media_type) VALUES (?1, ?2, 2);",
                    params![format!(r"C:\Media\dummy_{i}.mp4"), payload],
                )
                .unwrap();
            }
            let ps: i64 = conn
                .query_row("PRAGMA page_size;", [], |r| r.get(0))
                .unwrap();
            let rp: i64 = conn
                .query_row(
                    "SELECT rootpage FROM sqlite_master WHERE type='table' AND name='media_records';",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            (ps as usize, rp as usize)
        };

        // Overwrite `media_records` root page with 0xFF bytes to trigger genuine SQLITE_CORRUPT
        let mut bytes = std::fs::read(&db_path).unwrap();
        let offset = (media_root_page - 1) * page_size;
        bytes[offset..offset + page_size].fill(0xFF);
        std::fs::write(&db_path, &bytes).unwrap();

        // Reopen -> salvages both playlists with exact order & duplicates intact!
        let recovered = CineveilDb::open_in_folder(dir.path()).unwrap();
        assert!(dir.path().join("cineveil.db.corrupt").exists());

        let valid = recovered.load_playlist("pl_valid").unwrap().unwrap();
        assert_eq!(valid.display_name, "Favorites Mix");
        assert_eq!(valid.last_updated_unix_ms, 1_768_473_000_000);
        assert_eq!(valid.items.len(), 3);
        assert_eq!(valid.items[0].path, r"C:\Media\track_b.mp3");
        assert_eq!(valid.items[1].path, r"C:\Media\track_a.mp3");
        assert_eq!(valid.items[2].path, r"C:\Media\track_b.mp3");

        let bad_ts = recovered.load_playlist("pl_bad_ts").unwrap().unwrap();
        assert_eq!(bad_ts.display_name, "Damaged Timestamp");
        assert!(bad_ts.last_updated_unix_ms > 0);
        assert_eq!(bad_ts.items.len(), 1);
        assert_eq!(bad_ts.items[0].path, r"C:\Media\track_c.mp3");
    }

    #[test]
    fn batch_list_playlists_preserves_order_empty_and_duplicates() {
        let dir = tempdir().unwrap();
        let db = CineveilDb::open_in_folder(dir.path()).unwrap();

        db.save_playlist(&PlaylistRecord {
            id: "pl_old".to_owned(),
            display_name: "Old Empty".to_owned(),
            last_updated_unix_ms: 1_000,
            items: Vec::new(),
        })
        .unwrap();
        db.save_playlist(&PlaylistRecord {
            id: "pl_mid".to_owned(),
            display_name: "Middle Mix".to_owned(),
            last_updated_unix_ms: 2_000,
            items: vec![
                MediaRecord::minimal(r"C:\Media\z.mp4", MediaKind::Video),
                MediaRecord::minimal(r"C:\Media\a.mp4", MediaKind::Video),
                MediaRecord::minimal(r"C:\Media\z.mp4", MediaKind::Video),
            ],
        })
        .unwrap();
        db.save_playlist(&PlaylistRecord {
            id: "pl_new".to_owned(),
            display_name: "Newest".to_owned(),
            last_updated_unix_ms: 3_000,
            items: vec![MediaRecord::minimal(
                r"C:\Media\only.flac",
                MediaKind::Music,
            )],
        })
        .unwrap();

        let lists = db.list_playlists().unwrap();
        assert_eq!(lists.len(), 3);
        assert_eq!(lists[0].id, "pl_new");
        assert_eq!(lists[0].items.len(), 1);
        assert_eq!(lists[1].id, "pl_mid");
        let mid_paths: Vec<&str> = lists[1].items.iter().map(|i| i.path.as_str()).collect();
        assert_eq!(
            mid_paths,
            vec![r"C:\Media\z.mp4", r"C:\Media\a.mp4", r"C:\Media\z.mp4"]
        );
        assert_eq!(lists[2].id, "pl_old");
        assert!(lists[2].items.is_empty());
    }

    #[test]
    fn shared_folder_can_exist_in_both_video_and_music_libraries_and_upgrades_legacy_unique() {
        let dir = tempdir().unwrap();
        let db_path = dir.path().join(DB_FILE_NAME);
        {
            // Simulate legacy cache table where `path` had a global UNIQUE constraint.
            let conn = Connection::open(&db_path).unwrap();
            conn.execute_batch(
                "CREATE TABLE library_folders (id INTEGER PRIMARY KEY AUTOINCREMENT, path TEXT NOT NULL UNIQUE, media_type INTEGER NOT NULL);",
            )
            .unwrap();
        }
        let db = CineveilDb::open_in_folder(dir.path()).unwrap();
        let shared = vec![r"D:\MixedMedia".to_owned()];
        db.save_library_cache(MediaKind::Video, &shared, &[])
            .unwrap();
        db.save_library_cache(MediaKind::Music, &shared, &[])
            .unwrap();

        assert_eq!(
            db.load_library_cache(MediaKind::Video)
                .unwrap()
                .folder_paths,
            shared
        );
        assert_eq!(
            db.load_library_cache(MediaKind::Music)
                .unwrap()
                .folder_paths,
            shared
        );
    }

    #[test]
    fn durable_playlist_writes_restore_normal_sync_and_checkpoint_truncates_wal() {
        let dir = tempdir().unwrap();
        let db = CineveilDb::open_in_folder(dir.path()).unwrap();
        let pl = PlaylistRecord {
            id: "pl-durable".to_owned(),
            display_name: "Favorites".to_owned(),
            last_updated_unix_ms: 1000,
            items: vec![MediaRecord::minimal(
                r"D:\Cinema\Film.mkv",
                MediaKind::Video,
            )],
        };
        db.save_playlist(&pl).unwrap();
        assert!(db.rename_playlist("pl-durable", "Night Cinema").unwrap());

        // `synchronous` must be restored to NORMAL (1) after durable FULL (2) mutations.
        let sync_mode: i64 = {
            let conn = db.lock_conn();
            conn.query_row("PRAGMA synchronous;", [], |r| r.get(0))
                .unwrap()
        };
        assert_eq!(sync_mode, 1);

        db.checkpoint().unwrap();
        let wal_path = dir.path().join("cineveil.db-wal");
        if wal_path.exists() {
            assert_eq!(std::fs::metadata(&wal_path).unwrap().len(), 0);
        }

        // Reopen cleanly and verify durable playlist survived checkpoint.
        drop(db);
        let reopened = CineveilDb::open_in_folder(dir.path()).unwrap();
        let loaded = reopened.load_playlist("pl-durable").unwrap().unwrap();
        assert_eq!(loaded.display_name, "Night Cinema");
        assert_eq!(loaded.items.len(), 1);
    }
}
