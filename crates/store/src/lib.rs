//! Local storage for nalialia: one SQLite file on the user's device, never
//! synced anywhere.
//!
//! - Every finished transcript segment is written immediately in its own
//!   transaction with `synchronous=FULL`, so a crash or a dead laptop keeps
//!   everything up to that moment.
//! - Sessions still marked as recording at startup were interrupted;
//!   [`Store::recover_interrupted`] marks them and returns them so the app
//!   can reopen them.
//! - Full-text search over every meeting uses FTS5, kept in sync by triggers.
//! - Speaker renames apply everywhere at once (segments point at speakers);
//!   a single line can be reassigned; text edits keep the timecodes.
//!
//! Voice embeddings are never stored (decision DA-3).

mod schema;

use std::path::Path;

use rusqlite::{Connection, OptionalExtension, Transaction, params};

pub type Id = i64;

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error(transparent)]
    Sql(#[from] rusqlite::Error),
    #[error("{0} {1} not found")]
    NotFound(&'static str, Id),
    #[error("database is from a newer nalialia (schema {found}, this build knows {known})")]
    TooNew { found: i64, known: i64 },
}

pub type Result<T> = std::result::Result<T, StoreError>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionKind {
    Live,
    File,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionStatus {
    Recording,
    Processing,
    Done,
    Interrupted,
}

impl SessionKind {
    fn as_str(self) -> &'static str {
        match self {
            SessionKind::Live => "live",
            SessionKind::File => "file",
        }
    }
    fn parse(s: &str) -> Self {
        if s == "file" {
            SessionKind::File
        } else {
            SessionKind::Live
        }
    }
}

impl SessionStatus {
    fn as_str(self) -> &'static str {
        match self {
            SessionStatus::Recording => "recording",
            SessionStatus::Processing => "processing",
            SessionStatus::Done => "done",
            SessionStatus::Interrupted => "interrupted",
        }
    }
    fn parse(s: &str) -> Self {
        match s {
            "recording" => SessionStatus::Recording,
            "processing" => SessionStatus::Processing,
            "interrupted" => SessionStatus::Interrupted,
            _ => SessionStatus::Done,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Session {
    pub id: Id,
    pub title: String,
    pub kind: SessionKind,
    /// Source file path for file sessions.
    pub source: Option<String>,
    /// RFC 3339 UTC, supplied by the caller.
    pub started_at: String,
    pub ended_at: Option<String>,
    pub status: SessionStatus,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Speaker {
    pub id: Id,
    pub session_id: Id,
    /// 1-based number for the generic label ("Speaker 2"); 0 for "me".
    pub number: i64,
    /// User-given name; `None` shows the generic label.
    pub name: Option<String>,
    /// The microphone track's owner.
    pub is_me: bool,
    /// Live voice with too little speech yet; shown as "Speaker ?".
    pub provisional: bool,
}

/// A finished segment to append.
#[derive(Debug, Clone, PartialEq)]
pub struct NewSegment {
    pub speaker_id: Option<Id>,
    /// Milliseconds from the start of the meeting or file.
    pub start_ms: i64,
    pub end_ms: i64,
    /// Wall-clock time of `start_ms` for live sessions (RFC 3339), for the
    /// clock-time timecode setting.
    pub wall_clock: Option<String>,
    /// ISO 639-1 code of the spoken language, when known.
    pub lang: Option<String>,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Segment {
    pub id: Id,
    pub session_id: Id,
    pub speaker_id: Option<Id>,
    pub start_ms: i64,
    pub end_ms: i64,
    pub wall_clock: Option<String>,
    pub lang: Option<String>,
    pub text: String,
    /// True once the user changed the text; the recognizer's text is kept in
    /// `original_text`.
    pub edited: bool,
    pub original_text: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SearchHit {
    pub session_id: Id,
    pub session_title: String,
    pub segment_id: Id,
    pub start_ms: i64,
    /// Matched text with the hit wrapped in `[` `]`.
    pub snippet: String,
}

pub struct Store {
    conn: Connection,
}

impl Store {
    /// Opens (creating if needed) the database at `path` and migrates it.
    pub fn open(path: &Path) -> Result<Self> {
        let conn = Connection::open(path)?;
        Self::init(conn)
    }

    /// In-memory database, for tests.
    pub fn open_in_memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> Result<Self> {
        // WAL keeps readers (search, UI) from blocking the writer;
        // FULL syncs each commit to disk so a power loss keeps it.
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "FULL")?;
        // On macOS plain fsync can leave data in the drive's cache; F_FULLFSYNC
        // makes "synced" mean "on the platter/flash". No effect elsewhere.
        conn.pragma_update(None, "fullfsync", "ON")?;
        conn.pragma_update(None, "checkpoint_fullfsync", "ON")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        schema::migrate(&conn)?;
        Ok(Self { conn })
    }

    // ---- sessions -------------------------------------------------------

    pub fn create_session(
        &self,
        kind: SessionKind,
        title: &str,
        source: Option<&str>,
        started_at: &str,
    ) -> Result<Id> {
        self.conn.execute(
            "INSERT INTO sessions (title, kind, source, started_at, status)
             VALUES (?1, ?2, ?3, ?4, 'recording')",
            params![title, kind.as_str(), source, started_at],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn set_session_status(
        &self,
        id: Id,
        status: SessionStatus,
        ended_at: Option<&str>,
    ) -> Result<()> {
        let n = self.conn.execute(
            "UPDATE sessions SET status = ?2, ended_at = COALESCE(?3, ended_at) WHERE id = ?1",
            params![id, status.as_str(), ended_at],
        )?;
        if n == 0 {
            return Err(StoreError::NotFound("session", id));
        }
        Ok(())
    }

    pub fn rename_session(&self, id: Id, title: &str) -> Result<()> {
        let n = self.conn.execute(
            "UPDATE sessions SET title = ?2 WHERE id = ?1",
            params![id, title],
        )?;
        if n == 0 {
            return Err(StoreError::NotFound("session", id));
        }
        Ok(())
    }

    pub fn session(&self, id: Id) -> Result<Session> {
        self.conn
            .query_row(
                "SELECT id, title, kind, source, started_at, ended_at, status FROM sessions WHERE id = ?1",
                [id],
                row_session,
            )
            .optional()?
            .ok_or(StoreError::NotFound("session", id))
    }

    /// Newest first.
    pub fn sessions(&self) -> Result<Vec<Session>> {
        let mut st = self.conn.prepare(
            "SELECT id, title, kind, source, started_at, ended_at, status
             FROM sessions ORDER BY started_at DESC, id DESC",
        )?;
        let rows = st.query_map([], row_session)?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Deletes a session with its speakers and segments.
    pub fn delete_session(&self, id: Id) -> Result<()> {
        let n = self
            .conn
            .execute("DELETE FROM sessions WHERE id = ?1", [id])?;
        if n == 0 {
            return Err(StoreError::NotFound("session", id));
        }
        Ok(())
    }

    /// Call once at startup: sessions left in `recording` or `processing`
    /// were cut off by a crash or power loss. Marks them interrupted and
    /// returns them so the app can reopen them; their segments are intact.
    pub fn recover_interrupted(&self) -> Result<Vec<Session>> {
        let tx = self.conn.unchecked_transaction()?;
        let ids: Vec<Id> = {
            let mut st =
                tx.prepare("SELECT id FROM sessions WHERE status IN ('recording', 'processing')")?;
            st.query_map([], |r| r.get(0))?
                .collect::<std::result::Result<_, _>>()?
        };
        tx.execute(
            "UPDATE sessions SET status = 'interrupted' WHERE status IN ('recording', 'processing')",
            [],
        )?;
        tx.commit()?;
        ids.into_iter().map(|id| self.session(id)).collect()
    }

    // ---- speakers -------------------------------------------------------

    /// Adds the next generic speaker ("Speaker n") or "me".
    pub fn add_speaker(&self, session_id: Id, is_me: bool, provisional: bool) -> Result<Id> {
        let number: i64 = if is_me {
            0
        } else {
            self.conn.query_row(
                "SELECT COALESCE(MAX(number), 0) + 1 FROM speakers WHERE session_id = ?1 AND is_me = 0",
                [session_id],
                |r| r.get(0),
            )?
        };
        self.conn.execute(
            "INSERT INTO speakers (session_id, number, is_me, provisional) VALUES (?1, ?2, ?3, ?4)",
            params![session_id, number, is_me, provisional],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    /// Renames a speaker everywhere in the session; `None` restores the
    /// generic label.
    pub fn rename_speaker(&self, speaker_id: Id, name: Option<&str>) -> Result<()> {
        let name = name.map(str::trim).filter(|n| !n.is_empty());
        let n = self.conn.execute(
            "UPDATE speakers SET name = ?2 WHERE id = ?1",
            params![speaker_id, name],
        )?;
        if n == 0 {
            return Err(StoreError::NotFound("speaker", speaker_id));
        }
        Ok(())
    }

    pub fn set_speaker_provisional(&self, speaker_id: Id, provisional: bool) -> Result<()> {
        let n = self.conn.execute(
            "UPDATE speakers SET provisional = ?2 WHERE id = ?1",
            params![speaker_id, provisional],
        )?;
        if n == 0 {
            return Err(StoreError::NotFound("speaker", speaker_id));
        }
        Ok(())
    }

    pub fn speakers(&self, session_id: Id) -> Result<Vec<Speaker>> {
        let mut st = self.conn.prepare(
            "SELECT id, session_id, number, name, is_me, provisional FROM speakers
             WHERE session_id = ?1 ORDER BY is_me DESC, number",
        )?;
        let rows = st.query_map([session_id], |r| {
            Ok(Speaker {
                id: r.get(0)?,
                session_id: r.get(1)?,
                number: r.get(2)?,
                name: r.get(3)?,
                is_me: r.get(4)?,
                provisional: r.get(5)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Moves every segment of `from` to `into` and deletes `from`. Used when
    /// the end-of-session pass decides two voices are one person, or when a
    /// provisional speaker joins an existing one.
    pub fn merge_speakers(&self, from: Id, into: Id) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        tx.execute(
            "UPDATE segments SET speaker_id = ?2 WHERE speaker_id = ?1",
            params![from, into],
        )?;
        let n = tx.execute("DELETE FROM speakers WHERE id = ?1", [from])?;
        if n == 0 {
            return Err(StoreError::NotFound("speaker", from));
        }
        tx.commit()?;
        Ok(())
    }

    // ---- segments -------------------------------------------------------

    /// Appends a finished segment and commits it to disk before returning.
    pub fn append_segment(&self, session_id: Id, seg: &NewSegment) -> Result<Id> {
        self.conn.execute(
            "INSERT INTO segments (session_id, speaker_id, start_ms, end_ms, wall_clock, lang, text, original_text)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)",
            params![
                session_id,
                seg.speaker_id,
                seg.start_ms,
                seg.end_ms,
                seg.wall_clock,
                seg.lang,
                seg.text
            ],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    /// Changes one line's text; timecodes stay. The recognizer's original
    /// text is kept.
    pub fn edit_segment_text(&self, segment_id: Id, text: &str) -> Result<()> {
        let n = self.conn.execute(
            "UPDATE segments SET text = ?2, edited = (?2 <> original_text) WHERE id = ?1",
            params![segment_id, text],
        )?;
        if n == 0 {
            return Err(StoreError::NotFound("segment", segment_id));
        }
        Ok(())
    }

    /// Gives one line to a different speaker (or none).
    pub fn reassign_segment(&self, segment_id: Id, speaker_id: Option<Id>) -> Result<()> {
        let n = self.conn.execute(
            "UPDATE segments SET speaker_id = ?2 WHERE id = ?1",
            params![segment_id, speaker_id],
        )?;
        if n == 0 {
            return Err(StoreError::NotFound("segment", segment_id));
        }
        Ok(())
    }

    /// Applies the end-of-session relabelling in one transaction.
    pub fn set_segment_speakers(&self, assignments: &[(Id, Option<Id>)]) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        set_speakers(&tx, assignments)?;
        tx.commit()?;
        Ok(())
    }

    /// The session's segments in time order.
    pub fn segments(&self, session_id: Id) -> Result<Vec<Segment>> {
        let mut st = self.conn.prepare(
            "SELECT id, session_id, speaker_id, start_ms, end_ms, wall_clock, lang, text, edited, original_text
             FROM segments WHERE session_id = ?1 ORDER BY start_ms, id",
        )?;
        let rows = st.query_map([session_id], |r| {
            Ok(Segment {
                id: r.get(0)?,
                session_id: r.get(1)?,
                speaker_id: r.get(2)?,
                start_ms: r.get(3)?,
                end_ms: r.get(4)?,
                wall_clock: r.get(5)?,
                lang: r.get(6)?,
                text: r.get(7)?,
                edited: r.get(8)?,
                original_text: r.get(9)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    // ---- search ---------------------------------------------------------

    /// Full-text search across every meeting. Each whitespace-separated word
    /// must appear (prefix match), so typing "сесі" finds "сесія".
    pub fn search(&self, query: &str, limit: usize) -> Result<Vec<SearchHit>> {
        let Some(fts) = fts_query(query) else {
            return Ok(Vec::new());
        };
        let mut st = self.conn.prepare(
            "SELECT s.session_id, ss.title, s.id, s.start_ms,
                    snippet(segments_fts, 0, '[', ']', '…', 12)
             FROM segments_fts
             JOIN segments s ON s.id = segments_fts.rowid
             JOIN sessions ss ON ss.id = s.session_id
             WHERE segments_fts MATCH ?1
             ORDER BY rank LIMIT ?2",
        )?;
        let rows = st.query_map(params![fts, limit as i64], |r| {
            Ok(SearchHit {
                session_id: r.get(0)?,
                session_title: r.get(1)?,
                segment_id: r.get(2)?,
                start_ms: r.get(3)?,
                snippet: r.get(4)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    // ---- settings -------------------------------------------------------

    pub fn setting(&self, key: &str) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| {
                r.get(0)
            })
            .optional()?)
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }
}

fn set_speakers(tx: &Transaction<'_>, assignments: &[(Id, Option<Id>)]) -> Result<()> {
    let mut st = tx.prepare("UPDATE segments SET speaker_id = ?2 WHERE id = ?1")?;
    for (segment, speaker) in assignments {
        st.execute(params![segment, speaker])?;
    }
    Ok(())
}

fn row_session(r: &rusqlite::Row<'_>) -> rusqlite::Result<Session> {
    Ok(Session {
        id: r.get(0)?,
        title: r.get(1)?,
        kind: SessionKind::parse(&r.get::<_, String>(2)?),
        source: r.get(3)?,
        started_at: r.get(4)?,
        ended_at: r.get(5)?,
        status: SessionStatus::parse(&r.get::<_, String>(6)?),
    })
}

/// Turns user input into a safe FTS5 query: every word quoted (so symbols
/// can't break the syntax) and prefix-matched, all words required.
fn fts_query(input: &str) -> Option<String> {
    let terms: Vec<String> = input
        .split_whitespace()
        .map(|w| w.replace('"', ""))
        .filter(|w| !w.is_empty())
        .map(|w| format!("\"{w}\"*"))
        .collect();
    if terms.is_empty() {
        None
    } else {
        Some(terms.join(" "))
    }
}

#[cfg(test)]
mod tests;
