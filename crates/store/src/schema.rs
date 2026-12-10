//! Schema and forward-only migrations, versioned with `PRAGMA user_version`.
//! Never edit a released migration; append a new one.

use rusqlite::Connection;

use crate::{Result, StoreError};

const MIGRATIONS: &[&str] = &[
    // 1: initial schema
    r#"
    CREATE TABLE sessions (
        id          INTEGER PRIMARY KEY,
        title       TEXT NOT NULL,
        kind        TEXT NOT NULL CHECK (kind IN ('live', 'file')),
        source      TEXT,
        started_at  TEXT NOT NULL,
        ended_at    TEXT,
        status      TEXT NOT NULL CHECK (status IN ('recording', 'processing', 'done', 'interrupted'))
    );

    CREATE TABLE speakers (
        id          INTEGER PRIMARY KEY,
        session_id  INTEGER NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
        number      INTEGER NOT NULL,
        name        TEXT,
        is_me       INTEGER NOT NULL DEFAULT 0,
        provisional INTEGER NOT NULL DEFAULT 0
    );
    CREATE INDEX speakers_session ON speakers(session_id);

    CREATE TABLE segments (
        id            INTEGER PRIMARY KEY,
        session_id    INTEGER NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
        speaker_id    INTEGER REFERENCES speakers(id) ON DELETE SET NULL,
        start_ms      INTEGER NOT NULL,
        end_ms        INTEGER NOT NULL,
        wall_clock    TEXT,
        lang          TEXT,
        text          TEXT NOT NULL,
        original_text TEXT NOT NULL,
        edited        INTEGER NOT NULL DEFAULT 0
    );
    CREATE INDEX segments_session_time ON segments(session_id, start_ms);
    CREATE INDEX segments_speaker ON segments(speaker_id);

    -- Full-text index over segment text, kept in sync by triggers.
    -- unicode61 with diacritics folded handles Cyrillic and Latin alike.
    CREATE VIRTUAL TABLE segments_fts USING fts5(
        text,
        content = 'segments',
        content_rowid = 'id',
        tokenize = "unicode61 remove_diacritics 2"
    );
    CREATE TRIGGER segments_ai AFTER INSERT ON segments BEGIN
        INSERT INTO segments_fts(rowid, text) VALUES (new.id, new.text);
    END;
    CREATE TRIGGER segments_ad AFTER DELETE ON segments BEGIN
        INSERT INTO segments_fts(segments_fts, rowid, text) VALUES ('delete', old.id, old.text);
    END;
    CREATE TRIGGER segments_au AFTER UPDATE OF text ON segments BEGIN
        INSERT INTO segments_fts(segments_fts, rowid, text) VALUES ('delete', old.id, old.text);
        INSERT INTO segments_fts(rowid, text) VALUES (new.id, new.text);
    END;

    CREATE TABLE settings (
        key   TEXT PRIMARY KEY,
        value TEXT NOT NULL
    );
    "#,
];

pub fn migrate(conn: &Connection) -> Result<()> {
    let known = MIGRATIONS.len() as i64;
    let current: i64 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
    if current > known {
        return Err(StoreError::TooNew {
            found: current,
            known,
        });
    }
    for (i, sql) in MIGRATIONS.iter().enumerate().skip(current as usize) {
        let tx = conn.unchecked_transaction()?;
        tx.execute_batch(sql)?;
        tx.pragma_update(None, "user_version", (i + 1) as i64)?;
        tx.commit()?;
    }
    Ok(())
}
