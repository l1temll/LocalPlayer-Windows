use anyhow::Result;
use lplay_core::{
    now_unix, ArtistProfile, ArtistProfileBackup, DownloadState, FollowedArtist,
    FollowedArtistBackup, LibraryBackupPayload, ListeningEvent, ListeningEventBackup, LyricLine,
    LyricsSource, MissingTrackBackup, Playlist, PlaylistBackup, PlaylistMissingTrack, Track,
    TrackFeedbackStatus, TrackLyrics,
};
use parking_lot::Mutex;
use rusqlite::{params, Connection, OptionalExtension, Row};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;
use uuid::Uuid;

pub const LATEST_SCHEMA_VERSION: i32 = 7;

#[derive(Clone)]
pub struct DatabaseManager {
    conn: Arc<Mutex<Connection>>,
}

impl DatabaseManager {
    pub fn open(path: &Path) -> Result<Self> {
        let conn = Connection::open(path)?;
        conn.busy_timeout(std::time::Duration::from_millis(5000))?;
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA foreign_keys = ON;
             PRAGMA synchronous = NORMAL;",
        )?;
        let db = Self {
            conn: Arc::new(Mutex::new(conn)),
        };
        db.init_schema()?;
        Ok(db)
    }

    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        conn.execute_batch("PRAGMA foreign_keys = ON;")?;
        let db = Self {
            conn: Arc::new(Mutex::new(conn)),
        };
        db.init_schema()?;
        Ok(db)
    }

    fn init_schema(&self) -> Result<()> {
        let conn = self.conn.lock();
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS tracks (
                id TEXT PRIMARY KEY,
                title TEXT NOT NULL,
                artist TEXT NOT NULL,
                album TEXT NOT NULL DEFAULT '',
                duration REAL NOT NULL DEFAULT 0,
                genre TEXT NOT NULL DEFAULT '',
                tags TEXT NOT NULL DEFAULT '',
                source_id TEXT NOT NULL,
                remote_id TEXT NOT NULL,
                remote_url TEXT,
                artwork_remote_url TEXT,
                relative_artwork_path TEXT,
                relative_audio_path TEXT,
                hls_bookmark_data BLOB,
                hls_relative_path TEXT,
                content_hash TEXT,
                format TEXT NOT NULL DEFAULT '',
                file_size INTEGER NOT NULL DEFAULT 0,
                download_state TEXT NOT NULL DEFAULT 'notDownloaded',
                download_error TEXT,
                date_added REAL NOT NULL,
                is_discovery INTEGER NOT NULL DEFAULT 0,
                canonical_artist TEXT,
                clean_title TEXT,
                artist_key TEXT,
                featured_artist_keys TEXT,
                version_tag TEXT,
                loudness_db REAL,
                peak_linear REAL,
                is_favorite INTEGER NOT NULL DEFAULT 0,
                favorited_at REAL,
                UNIQUE(source_id, remote_id)
            );
            CREATE TABLE IF NOT EXISTS playlists (
                id TEXT PRIMARY KEY,
                title TEXT NOT NULL,
                source_url TEXT,
                artwork_path TEXT,
                created_at REAL NOT NULL
            );
            CREATE TABLE IF NOT EXISTS playlist_tracks (
                playlist_id TEXT NOT NULL,
                track_id TEXT NOT NULL,
                position INTEGER NOT NULL,
                PRIMARY KEY (playlist_id, track_id),
                FOREIGN KEY (playlist_id) REFERENCES playlists(id) ON DELETE CASCADE,
                FOREIGN KEY (track_id) REFERENCES tracks(id) ON DELETE CASCADE
            );
            CREATE TABLE IF NOT EXISTS listening_events (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                track_id TEXT NOT NULL,
                started_at REAL NOT NULL,
                listened_duration REAL NOT NULL,
                completion_ratio REAL NOT NULL,
                was_skipped INTEGER NOT NULL DEFAULT 0,
                FOREIGN KEY (track_id) REFERENCES tracks(id) ON DELETE CASCADE
            );
            CREATE TABLE IF NOT EXISTS track_feedback (
                track_id TEXT PRIMARY KEY,
                status INTEGER NOT NULL DEFAULT 0,
                updated_at REAL NOT NULL,
                FOREIGN KEY (track_id) REFERENCES tracks(id) ON DELETE CASCADE
            );
            CREATE TABLE IF NOT EXISTS track_lyrics (
                track_id TEXT PRIMARY KEY,
                source TEXT NOT NULL,
                plain_text TEXT NOT NULL DEFAULT '',
                lrc_text TEXT,
                updated_at REAL NOT NULL,
                FOREIGN KEY (track_id) REFERENCES tracks(id) ON DELETE CASCADE
            );
            CREATE TABLE IF NOT EXISTS followed_artists (
                artist_key TEXT PRIMARY KEY,
                display_name TEXT NOT NULL,
                followed_at REAL NOT NULL
            );
            CREATE TABLE IF NOT EXISTS artist_profiles (
                artist_key TEXT PRIMARY KEY,
                display_name TEXT NOT NULL,
                avatar_url TEXT,
                sc_user_id TEXT,
                is_verified INTEGER DEFAULT 0,
                updated_at REAL
            );
            CREATE TABLE IF NOT EXISTS playlist_missing_tracks (
                id TEXT PRIMARY KEY,
                playlist_id TEXT NOT NULL,
                original_title TEXT NOT NULL,
                original_artist TEXT NOT NULL,
                duration_ms INTEGER NOT NULL DEFAULT 0,
                source_platform TEXT NOT NULL DEFAULT '',
                reason TEXT NOT NULL DEFAULT '',
                position INTEGER NOT NULL DEFAULT 0,
                created_at REAL NOT NULL,
                FOREIGN KEY (playlist_id) REFERENCES playlists(id) ON DELETE CASCADE
            );
            CREATE INDEX IF NOT EXISTS idx_tracks_hash ON tracks(content_hash);
            CREATE INDEX IF NOT EXISTS idx_tracks_state ON tracks(download_state);
            CREATE INDEX IF NOT EXISTS idx_tracks_artist_key ON tracks(artist_key);
            CREATE INDEX IF NOT EXISTS idx_tracks_favorites ON tracks(is_favorite, favorited_at DESC);
            CREATE INDEX IF NOT EXISTS idx_playlist_tracks_pos ON playlist_tracks(playlist_id, position);
            CREATE INDEX IF NOT EXISTS idx_playlist_tracks_track ON playlist_tracks(track_id);
            CREATE INDEX IF NOT EXISTS idx_events_track ON listening_events(track_id);
            CREATE INDEX IF NOT EXISTS idx_events_time ON listening_events(started_at DESC);
            CREATE INDEX IF NOT EXISTS idx_missing_tracks_playlist ON playlist_missing_tracks(playlist_id, position);
            PRAGMA user_version = 7;",
        )?;
        Ok(())
    }

    fn row_to_track(row: &Row<'_>) -> rusqlite::Result<Track> {
        let feat_raw: Option<String> = row.get(25)?;
        let featured_artist_keys = feat_raw
            .map(|s| {
                if s.trim_start().starts_with('[') {
                    serde_json::from_str::<Vec<String>>(&s).unwrap_or_default()
                } else {
                    s.split('|')
                        .filter(|p| !p.is_empty())
                        .map(|p| p.to_string())
                        .collect()
                }
            })
            .unwrap_or_default();
        let state_str: String = row.get(18)?;
        Ok(Track {
            id: row.get(0)?,
            title: row.get(1)?,
            artist: row.get(2)?,
            album: row.get(3)?,
            duration: row.get(4)?,
            genre: row.get(5)?,
            tags: row.get(6)?,
            source_id: row.get(7)?,
            remote_id: row.get(8)?,
            remote_url: row.get(9)?,
            artwork_remote_url: row.get(10)?,
            relative_artwork_path: row.get(11)?,
            relative_audio_path: row.get(12)?,
            hls_bookmark_data: row.get(13)?,
            hls_relative_path: row.get(14)?,
            content_hash: row.get(15)?,
            format: row.get(16)?,
            file_size: row.get(17)?,
            download_state: DownloadState::from_db_str(&state_str),
            download_error: row.get(19)?,
            date_added: row.get(20)?,
            is_discovery: row.get::<_, i64>(21)? != 0,
            canonical_artist: row.get(22)?,
            clean_title: row.get(23)?,
            artist_key: row.get(24)?,
            featured_artist_keys,
            version_tag: row.get(26)?,
            loudness_db: row.get(27)?,
            peak_linear: row.get(28)?,
            is_favorite: row.get::<_, i64>(29)? != 0,
            favorited_at: row.get(30)?,
        })
    }

    const TRACK_COLS: &'static str = "id, title, artist, album, duration, genre, tags, source_id, remote_id, remote_url, artwork_remote_url, relative_artwork_path, relative_audio_path, hls_bookmark_data, hls_relative_path, content_hash, format, file_size, download_state, download_error, date_added, is_discovery, canonical_artist, clean_title, artist_key, featured_artist_keys, version_tag, loudness_db, peak_linear, is_favorite, favorited_at";

    /// Upsert track by UNIQUE(source_id, remote_id), returning the canonical track ID in DB.
    pub fn upsert_track(&self, track: &Track) -> Result<String> {
        let conn = self.conn.lock();
        let existing: Option<String> = conn
            .query_row(
                "SELECT id FROM tracks WHERE source_id = ?1 AND remote_id = ?2",
                params![track.source_id, track.remote_id],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(id) = existing {
            return Ok(id);
        }
        let feat_json = serde_json::to_string(&track.featured_artist_keys)?;
        conn.execute(
            &format!(
                "INSERT INTO tracks ({}) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22,?23,?24,?25,?26,?27,?28,?29,?30,?31)",
                Self::TRACK_COLS
            ),
            params![
                track.id,
                track.title,
                track.artist,
                track.album,
                track.duration,
                track.genre,
                track.tags,
                track.source_id,
                track.remote_id,
                track.remote_url,
                track.artwork_remote_url,
                track.relative_artwork_path,
                track.relative_audio_path,
                track.hls_bookmark_data,
                track.hls_relative_path,
                track.content_hash,
                track.format,
                track.file_size,
                track.download_state.as_db_str(),
                track.download_error,
                track.date_added,
                track.is_discovery as i64,
                track.canonical_artist,
                track.clean_title,
                track.artist_key,
                feat_json,
                track.version_tag,
                track.loudness_db,
                track.peak_linear,
                track.is_favorite as i64,
                track.favorited_at,
            ],
        )?;
        Ok(track.id.clone())
    }

    pub fn update_track_metadata(
        &self,
        id: &str,
        title: &str,
        artist: &str,
        album: &str,
        genre: &str,
    ) -> Result<()> {
        let resolved = lplay_core::artist_resolver::resolve(title, artist, None);
        let feat_json = serde_json::to_string(&resolved.featured_artist_keys)?;
        let conn = self.conn.lock();
        conn.execute(
            "UPDATE tracks SET title=?2, artist=?3, album=?4, genre=?5, canonical_artist=?6, clean_title=?7, artist_key=?8, featured_artist_keys=?9, version_tag=?10 WHERE id=?1",
            params![
                id,
                title,
                artist,
                album,
                genre,
                resolved.canonical_artist,
                resolved.clean_title,
                resolved.artist_key,
                feat_json,
                resolved.version_tag
            ],
        )?;
        Ok(())
    }

    pub fn update_track_download_state(
        &self,
        id: &str,
        state: DownloadState,
        relative_audio_path: Option<&str>,
        format: Option<&str>,
        file_size: Option<i64>,
        error: Option<&str>,
    ) -> Result<()> {
        let conn = self.conn.lock();
        conn.execute(
            "UPDATE tracks SET download_state=?2, relative_audio_path=COALESCE(?3, relative_audio_path), format=COALESCE(?4, format), file_size=COALESCE(?5, file_size), download_error=?6 WHERE id=?1",
            params![
                id,
                state.as_db_str(),
                relative_audio_path,
                format,
                file_size,
                error
            ],
        )?;
        Ok(())
    }

    pub fn clear_track_download(&self, id: &str) -> Result<()> {
        let conn = self.conn.lock();
        conn.execute(
            "UPDATE tracks SET download_state='notDownloaded', relative_audio_path=NULL, hls_relative_path=NULL, hls_bookmark_data=NULL, file_size=0, format='', download_error=NULL WHERE id=?1",
            params![id],
        )?;
        Ok(())
    }

    pub fn update_track_artwork(&self, id: &str, rel_path: &str) -> Result<()> {
        let conn = self.conn.lock();
        conn.execute(
            "UPDATE tracks SET relative_artwork_path=?2 WHERE id=?1",
            params![id, rel_path],
        )?;
        Ok(())
    }

    pub fn update_track_loudness(&self, id: &str, loudness_db: f64, peak_linear: f64) -> Result<()> {
        let conn = self.conn.lock();
        conn.execute(
            "UPDATE tracks SET loudness_db=?2, peak_linear=?3 WHERE id=?1",
            params![id, loudness_db, peak_linear],
        )?;
        Ok(())
    }

    pub fn set_track_favorite(&self, id: &str, fav: bool) -> Result<()> {
        let conn = self.conn.lock();
        let ts = if fav { Some(now_unix()) } else { None };
        conn.execute(
            "UPDATE tracks SET is_favorite=?2, favorited_at=?3 WHERE id=?1",
            params![id, fav as i64, ts],
        )?;
        Ok(())
    }

    pub fn find_track_by_hash(&self, hash: &str) -> Result<Option<Track>> {
        let conn = self.conn.lock();
        let sql = format!("SELECT {} FROM tracks WHERE content_hash=?1 LIMIT 1", Self::TRACK_COLS);
        Ok(conn
            .query_row(&sql, params![hash], Self::row_to_track)
            .optional()?)
    }

    pub fn get_track(&self, id: &str) -> Result<Option<Track>> {
        let conn = self.conn.lock();
        let sql = format!("SELECT {} FROM tracks WHERE id=?1", Self::TRACK_COLS);
        Ok(conn
            .query_row(&sql, params![id], Self::row_to_track)
            .optional()?)
    }

    pub fn get_all_tracks(&self) -> Result<Vec<Track>> {
        let conn = self.conn.lock();
        let sql = format!("SELECT {} FROM tracks ORDER BY date_added DESC", Self::TRACK_COLS);
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map([], Self::row_to_track)?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn delete_track(&self, id: &str) -> Result<()> {
        let conn = self.conn.lock();
        conn.execute("DELETE FROM tracks WHERE id=?1", params![id])?;
        Ok(())
    }

    pub fn set_feedback(&self, track_id: &str, status: TrackFeedbackStatus) -> Result<()> {
        let conn = self.conn.lock();
        conn.execute(
            "INSERT INTO track_feedback (track_id, status, updated_at) VALUES (?1, ?2, ?3)
             ON CONFLICT(track_id) DO UPDATE SET status=excluded.status, updated_at=excluded.updated_at",
            params![track_id, status.as_i32(), now_unix()],
        )?;
        Ok(())
    }

    pub fn get_all_feedback(&self) -> Result<HashMap<String, TrackFeedbackStatus>> {
        let conn = self.conn.lock();
        let mut stmt = conn.prepare("SELECT track_id, status FROM track_feedback")?;
        let mut out = HashMap::new();
        let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i32>(1)?)))?;
        for r in rows {
            let (id, st) = r?;
            out.insert(id, TrackFeedbackStatus::from_i32(st));
        }
        Ok(out)
    }

    pub fn record_listening_event(
        &self,
        track_id: &str,
        listened_duration: f64,
        completion_ratio: f64,
        was_skipped: bool,
    ) -> Result<()> {
        if listened_duration < 2.0 {
            return Ok(());
        }
        let conn = self.conn.lock();
        conn.execute(
            "INSERT INTO listening_events (track_id, started_at, listened_duration, completion_ratio, was_skipped)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                track_id,
                now_unix(),
                listened_duration,
                completion_ratio.clamp(0.0, 1.0),
                was_skipped as i64
            ],
        )?;
        Ok(())
    }

    pub fn get_recent_events(&self, limit: usize) -> Result<Vec<ListeningEvent>> {
        let conn = self.conn.lock();
        let mut stmt = conn.prepare(
            "SELECT id, track_id, started_at, listened_duration, completion_ratio, was_skipped
             FROM listening_events ORDER BY started_at DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit as i64], |r| {
            Ok(ListeningEvent {
                id: r.get(0)?,
                track_id: r.get(1)?,
                started_at: r.get(2)?,
                listened_duration: r.get(3)?,
                completion_ratio: r.get(4)?,
                was_skipped: r.get::<_, i64>(5)? != 0,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn get_recent_track_ids(&self, limit: usize) -> Result<Vec<String>> {
        let conn = self.conn.lock();
        let mut stmt = conn.prepare(
            "SELECT track_id FROM listening_events
             GROUP BY track_id ORDER BY MAX(started_at) DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit as i64], |r| r.get(0))?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn get_top_month_track_ids(&self, limit: usize) -> Result<Vec<String>> {
        let cutoff = now_unix() - 30.0 * 86400.0;
        let conn = self.conn.lock();
        let mut stmt = conn.prepare(
            "SELECT track_id, COUNT(*) as cnt FROM listening_events
             WHERE started_at >= ?1 GROUP BY track_id ORDER BY cnt DESC LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![cutoff, limit as i64], |r| r.get(0))?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn clear_listening_history(&self) -> Result<()> {
        let conn = self.conn.lock();
        conn.execute("DELETE FROM listening_events", [])?;
        conn.execute("DELETE FROM track_feedback", [])?;
        Ok(())
    }

    // Playlists
    pub fn create_playlist(&self, title: &str, source_url: Option<&str>) -> Result<Playlist> {
        let p = Playlist {
            id: Uuid::new_v4().to_string(),
            title: title.trim().to_string(),
            source_url: source_url.map(|s| s.to_string()),
            artwork_path: None,
            created_at: now_unix(),
            track_count: 0,
            offline_count: 0,
            missing_count: 0,
        };
        let conn = self.conn.lock();
        conn.execute(
            "INSERT INTO playlists (id, title, source_url, artwork_path, created_at) VALUES (?1,?2,?3,?4,?5)",
            params![p.id, p.title, p.source_url, p.artwork_path, p.created_at],
        )?;
        Ok(p)
    }

    pub fn delete_playlist(&self, playlist_id: &str) -> Result<()> {
        let conn = self.conn.lock();
        conn.execute("DELETE FROM playlists WHERE id=?1", params![playlist_id])?;
        Ok(())
    }

    pub fn rename_playlist(&self, playlist_id: &str, title: &str) -> Result<()> {
        let conn = self.conn.lock();
        conn.execute(
            "UPDATE playlists SET title=?2 WHERE id=?1",
            params![playlist_id, title.trim()],
        )?;
        Ok(())
    }

    pub fn add_track_to_playlist(&self, playlist_id: &str, track_id: &str) -> Result<()> {
        let conn = self.conn.lock();
        let next_pos: i64 = conn.query_row(
            "SELECT COALESCE(MAX(position), -1) + 1 FROM playlist_tracks WHERE playlist_id=?1",
            params![playlist_id],
            |r| r.get(0),
        )?;
        conn.execute(
            "INSERT OR IGNORE INTO playlist_tracks (playlist_id, track_id, position) VALUES (?1,?2,?3)",
            params![playlist_id, track_id, next_pos],
        )?;
        Ok(())
    }

    pub fn remove_track_from_playlist(&self, playlist_id: &str, track_id: &str) -> Result<()> {
        let conn = self.conn.lock();
        conn.execute(
            "DELETE FROM playlist_tracks WHERE playlist_id=?1 AND track_id=?2",
            params![playlist_id, track_id],
        )?;
        Ok(())
    }

    pub fn get_playlists(&self) -> Result<Vec<Playlist>> {
        let conn = self.conn.lock();
        let mut stmt = conn.prepare(
            "SELECT p.id, p.title, p.source_url, p.artwork_path, p.created_at,
                (SELECT COUNT(*) FROM playlist_tracks pt WHERE pt.playlist_id = p.id) as tc,
                (SELECT COUNT(*) FROM playlist_tracks pt JOIN tracks t ON t.id = pt.track_id
                 WHERE pt.playlist_id = p.id AND t.download_state = 'downloaded') as oc,
                (SELECT COUNT(*) FROM playlist_missing_tracks mt WHERE mt.playlist_id = p.id) as mc
             FROM playlists p ORDER BY p.created_at DESC",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(Playlist {
                id: r.get(0)?,
                title: r.get(1)?,
                source_url: r.get(2)?,
                artwork_path: r.get(3)?,
                created_at: r.get(4)?,
                track_count: r.get::<_, i64>(5)? as usize,
                offline_count: r.get::<_, i64>(6)? as usize,
                missing_count: r.get::<_, i64>(7)? as usize,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn get_playlist_tracks(&self, playlist_id: &str) -> Result<Vec<Track>> {
        let conn = self.conn.lock();
        let sql = format!(
            "SELECT {} FROM tracks t JOIN playlist_tracks pt ON pt.track_id = t.id
             WHERE pt.playlist_id=?1 ORDER BY pt.position ASC",
            Self::TRACK_COLS
                .split(", ")
                .map(|c| format!("t.{c}"))
                .collect::<Vec<_>>()
                .join(", ")
        );
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map(params![playlist_id], Self::row_to_track)?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn get_all_playlist_track_ids(&self) -> Result<HashSet<String>> {
        let conn = self.conn.lock();
        let mut stmt = conn.prepare("SELECT DISTINCT track_id FROM playlist_tracks")?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
        let mut out = HashSet::new();
        for r in rows {
            out.insert(r?);
        }
        Ok(out)
    }

    // Missing tracks
    pub fn add_missing_track(&self, m: &PlaylistMissingTrack) -> Result<()> {
        let conn = self.conn.lock();
        conn.execute(
            "INSERT OR REPLACE INTO playlist_missing_tracks
             (id, playlist_id, original_title, original_artist, duration_ms, source_platform, reason, position, created_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)",
            params![
                m.id,
                m.playlist_id,
                m.original_title,
                m.original_artist,
                m.duration_ms,
                m.source_platform,
                m.reason,
                m.position,
                m.created_at
            ],
        )?;
        Ok(())
    }

    pub fn get_missing_tracks(&self, playlist_id: &str) -> Result<Vec<PlaylistMissingTrack>> {
        let conn = self.conn.lock();
        let mut stmt = conn.prepare(
            "SELECT id, playlist_id, original_title, original_artist, duration_ms, source_platform, reason, position, created_at
             FROM playlist_missing_tracks WHERE playlist_id=?1 ORDER BY position ASC",
        )?;
        let rows = stmt.query_map(params![playlist_id], |r| {
            Ok(PlaylistMissingTrack {
                id: r.get(0)?,
                playlist_id: r.get(1)?,
                original_title: r.get(2)?,
                original_artist: r.get(3)?,
                duration_ms: r.get(4)?,
                source_platform: r.get(5)?,
                reason: r.get(6)?,
                position: r.get(7)?,
                created_at: r.get(8)?,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn remove_missing_track(&self, id: &str) -> Result<()> {
        let conn = self.conn.lock();
        conn.execute("DELETE FROM playlist_missing_tracks WHERE id=?1", params![id])?;
        Ok(())
    }

    // Lyrics
    pub fn save_lyrics(&self, lyrics: &TrackLyrics) -> Result<()> {
        let conn = self.conn.lock();
        conn.execute(
            "INSERT INTO track_lyrics (track_id, source, plain_text, lrc_text, updated_at)
             VALUES (?1,?2,?3,?4,?5)
             ON CONFLICT(track_id) DO UPDATE SET source=excluded.source, plain_text=excluded.plain_text, lrc_text=excluded.lrc_text, updated_at=excluded.updated_at",
            params![
                lyrics.track_id,
                lyrics.source.as_str(),
                lyrics.plain_text,
                lyrics.lrc_text,
                now_unix()
            ],
        )?;
        Ok(())
    }

    pub fn get_lyrics(&self, track_id: &str) -> Result<Option<TrackLyrics>> {
        let conn = self.conn.lock();
        let row: Option<(String, String, Option<String>)> = conn
            .query_row(
                "SELECT source, plain_text, lrc_text FROM track_lyrics WHERE track_id=?1",
                params![track_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        Ok(row.map(|(src, plain, lrc)| {
            let lines = if let Some(ref lrc_text) = lrc {
                parse_lrc_lines(lrc_text)
            } else {
                plain
                    .lines()
                    .enumerate()
                    .map(|(id, t)| LyricLine {
                        id,
                        time_sec: None,
                        text: t.to_string(),
                    })
                    .collect()
            };
            TrackLyrics {
                track_id: track_id.to_string(),
                source: LyricsSource::from_db_str(&src),
                plain_text: plain,
                lrc_text: lrc,
                lines,
            }
        }))
    }

    // Followed artists & profiles
    pub fn set_artist_followed(&self, artist_key: &str, display_name: &str, follow: bool) -> Result<()> {
        let conn = self.conn.lock();
        if follow {
            conn.execute(
                "INSERT INTO followed_artists (artist_key, display_name, followed_at)
                 VALUES (?1,?2,?3) ON CONFLICT(artist_key) DO UPDATE SET display_name=excluded.display_name",
                params![artist_key, display_name, now_unix()],
            )?;
        } else {
            conn.execute("DELETE FROM followed_artists WHERE artist_key=?1", params![artist_key])?;
        }
        Ok(())
    }

    pub fn get_followed_artists(&self) -> Result<Vec<FollowedArtist>> {
        let conn = self.conn.lock();
        let mut stmt = conn.prepare("SELECT artist_key, display_name, followed_at FROM followed_artists")?;
        let rows = stmt.query_map([], |r| {
            Ok(FollowedArtist {
                artist_key: r.get(0)?,
                display_name: r.get(1)?,
                followed_at: r.get(2)?,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn upsert_artist_profile(&self, p: &ArtistProfile) -> Result<()> {
        let conn = self.conn.lock();
        conn.execute(
            "INSERT INTO artist_profiles (artist_key, display_name, avatar_url, sc_user_id, is_verified, updated_at)
             VALUES (?1,?2,?3,?4,?5,?6)
             ON CONFLICT(artist_key) DO UPDATE SET
               display_name=excluded.display_name,
               avatar_url=COALESCE(excluded.avatar_url, artist_profiles.avatar_url),
               sc_user_id=COALESCE(excluded.sc_user_id, artist_profiles.sc_user_id),
               is_verified=excluded.is_verified,
               updated_at=excluded.updated_at",
            params![
                p.artist_key,
                p.display_name,
                p.avatar_url,
                p.sc_user_id,
                p.is_verified as i64,
                p.updated_at
            ],
        )?;
        Ok(())
    }

    pub fn get_artist_profiles(&self) -> Result<HashMap<String, ArtistProfile>> {
        let conn = self.conn.lock();
        let mut stmt = conn.prepare(
            "SELECT artist_key, display_name, avatar_url, sc_user_id, is_verified, updated_at FROM artist_profiles",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(ArtistProfile {
                artist_key: r.get(0)?,
                display_name: r.get(1)?,
                avatar_url: r.get(2)?,
                sc_user_id: r.get(3)?,
                is_verified: r.get::<_, i64>(4)? != 0,
                updated_at: r.get::<_, Option<f64>>(5)?.unwrap_or(0.0),
            })
        })?;
        let mut out = HashMap::new();
        for r in rows {
            let p = r?;
            out.insert(p.artist_key.clone(), p);
        }
        Ok(out)
    }

    // JSON Backup & Restore (compatible with iOS LocalPlayer)
    pub fn export_backup_json(&self) -> Result<String> {
        let tracks = self.get_all_tracks()?;
        let track_pair: HashMap<String, String> = tracks
            .iter()
            .map(|t| (t.id.clone(), t.source_pair()))
            .collect();
        let playlists = self.get_playlists()?;
        let mut pl_backups = Vec::with_capacity(playlists.len());
        let mut missing_backups = Vec::new();
        for p in &playlists {
            let pts = self.get_playlist_tracks(&p.id)?;
            pl_backups.push(PlaylistBackup {
                title: p.title.clone(),
                source_url: p.source_url.clone(),
                track_source_pairs: pts.iter().map(|t| t.source_pair()).collect(),
                created_at: Some(p.created_at),
                artwork_path: p.artwork_path.clone(),
            });
            for m in self.get_missing_tracks(&p.id)? {
                missing_backups.push(MissingTrackBackup {
                    playlist_title: p.title.clone(),
                    playlist_source_url: p.source_url.clone(),
                    original_title: m.original_title,
                    original_artist: m.original_artist,
                    duration_ms: m.duration_ms,
                    source_platform: m.source_platform,
                    reason: m.reason,
                    position: m.position,
                    created_at: m.created_at,
                });
            }
        }
        let fb = self.get_all_feedback()?;
        let fb_map: HashMap<String, i32> = fb.iter().map(|(k, v)| (k.clone(), v.as_i32())).collect();
        let fb_pair: HashMap<String, i32> = fb
            .iter()
            .filter_map(|(id, st)| track_pair.get(id).map(|sp| (sp.clone(), st.as_i32())))
            .collect();
        let events = self
            .get_recent_events(5000)?
            .into_iter()
            .filter_map(|e| {
                track_pair.get(&e.track_id).map(|sp| ListeningEventBackup {
                    track_source_pair: sp.clone(),
                    started_at: e.started_at,
                    listened_duration: e.listened_duration,
                    completion_ratio: e.completion_ratio,
                    was_skipped: e.was_skipped,
                })
            })
            .collect();
        let followed = self
            .get_followed_artists()?
            .into_iter()
            .map(|a| FollowedArtistBackup {
                artist_key: a.artist_key,
                display_name: a.display_name,
                followed_at: a.followed_at,
            })
            .collect();
        let profiles = self
            .get_artist_profiles()?
            .into_values()
            .map(|p| ArtistProfileBackup {
                artist_key: p.artist_key,
                display_name: p.display_name,
                avatar_url: p.avatar_url,
                sc_user_id: p.sc_user_id,
                is_verified: p.is_verified,
                updated_at: p.updated_at,
            })
            .collect();

        let payload = LibraryBackupPayload {
            exported_at: now_unix(),
            tracks,
            playlists: pl_backups,
            feedback: fb_map,
            feedback_by_source_pair: Some(fb_pair),
            listening_events: Some(events),
            followed_artists: Some(followed),
            artist_profiles: Some(profiles),
            missing_tracks: Some(missing_backups),
        };
        Ok(serde_json::to_string_pretty(&payload)?)
    }

    pub fn import_backup_json(&self, json: &str) -> Result<(usize, usize)> {
        let payload: LibraryBackupPayload = serde_json::from_str(json)?;
        let mut pair_to_id: HashMap<String, String> = HashMap::new();
        for mut t in payload.tracks {
            // Remote tracks from iOS backup need re-downloading on Windows
            if t.source_id != "local" {
                t.relative_audio_path = None;
                t.hls_bookmark_data = None;
                t.hls_relative_path = None;
                t.download_state = DownloadState::NotDownloaded;
            }
            let id = self.upsert_track(&t)?;
            pair_to_id.insert(t.source_pair(), id);
        }
        let imported_tracks = pair_to_id.len();
        let mut imported_playlists = 0;
        for pb in payload.playlists {
            let p = self.create_playlist(&pb.title, pb.source_url.as_deref())?;
            for pair in pb.track_source_pairs {
                if let Some(tid) = pair_to_id.get(&pair) {
                    let _ = self.add_track_to_playlist(&p.id, tid);
                }
            }
            imported_playlists += 1;
        }
        if let Some(fb_pairs) = payload.feedback_by_source_pair {
            for (pair, st) in fb_pairs {
                if let Some(tid) = pair_to_id.get(&pair) {
                    let _ = self.set_feedback(tid, TrackFeedbackStatus::from_i32(st));
                }
            }
        }
        if let Some(followed) = payload.followed_artists {
            for a in followed {
                let _ = self.set_artist_followed(&a.artist_key, &a.display_name, true);
            }
        }
        if let Some(profiles) = payload.artist_profiles {
            for p in profiles {
                let _ = self.upsert_artist_profile(&ArtistProfile {
                    artist_key: p.artist_key,
                    display_name: p.display_name,
                    avatar_url: p.avatar_url,
                    sc_user_id: p.sc_user_id,
                    is_verified: p.is_verified,
                    updated_at: p.updated_at,
                });
            }
        }
        Ok((imported_tracks, imported_playlists))
    }
}

/// Shared LRC parser supporting `[mm:ss.xx]`, `[mm:ss:xxx]`, multiple timestamps per line, and `[offset:ms]`.
pub fn parse_lrc_lines(lrc: &str) -> Vec<LyricLine> {
    let mut offset_sec = 0.0f64;
    let mut entries: Vec<(f64, String)> = Vec::new();
    for raw in lrc.lines() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(rest) = line.strip_prefix("[offset:") {
            if let Some(val) = rest.strip_suffix(']') {
                if let Ok(ms) = val.trim().parse::<f64>() {
                    offset_sec = ms / 1000.0;
                }
            }
            continue;
        }
        let mut cursor = line;
        let mut times = Vec::new();
        while cursor.starts_with('[') {
            let Some(end) = cursor.find(']') else { break };
            let tag = &cursor[1..end];
            if let Some(t) = parse_timestamp(tag) {
                times.push(t);
                cursor = &cursor[end + 1..];
            } else {
                break;
            }
        }
        let text = cursor.trim().to_string();
        if !times.is_empty() && !text.is_empty() {
            for t in times {
                entries.push(((t + offset_sec).max(0.0), text.clone()));
            }
        }
    }
    entries.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    entries
        .into_iter()
        .enumerate()
        .map(|(id, (time_sec, text))| LyricLine {
            id,
            time_sec: Some(time_sec),
            text,
        })
        .collect()
}

fn parse_timestamp(tag: &str) -> Option<f64> {
    let (m_str, rest) = tag.split_once(':')?;
    let mins: f64 = m_str.trim().parse().ok()?;
    let (s_str, frac_opt) = if let Some((a, b)) = rest.split_once('.') {
        (a, Some(b))
    } else if let Some((a, b)) = rest.split_once(':') {
        (a, Some(b))
    } else {
        (rest, None)
    };
    let secs: f64 = s_str.trim().parse().ok()?;
    let frac = match frac_opt {
        Some(f) if f.len() == 2 => f.parse::<f64>().ok()? / 100.0,
        Some(f) if f.len() == 3 => f.parse::<f64>().ok()? / 1000.0,
        Some(f) if f.len() == 1 => f.parse::<f64>().ok()? / 10.0,
        Some(f) => format!("0.{f}").parse::<f64>().ok()?,
        None => 0.0,
    };
    Some(mins * 60.0 + secs + frac)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schema_and_lrc_work() {
        let db = DatabaseManager::open_in_memory().unwrap();
        let pl = db.create_playlist("Test", None).unwrap();
        assert_eq!(db.get_playlists().unwrap().len(), 1);
        db.delete_playlist(&pl.id).unwrap();
        assert!(db.get_playlists().unwrap().is_empty());

        let lines = parse_lrc_lines("[offset:500]\n[00:01.20]Привет\n[00:04:500]Мир");
        assert_eq!(lines.len(), 2);
        assert!((lines[0].time_sec.unwrap() - 1.7).abs() < 0.01);
        assert!((lines[1].time_sec.unwrap() - 5.0).abs() < 0.01);
    }
}
