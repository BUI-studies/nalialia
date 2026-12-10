//! Crash safety: a child process appends segments and is killed without
//! warning (SIGKILL on Unix, TerminateProcess on Windows). Every segment the
//! child reported as committed must be there after reopening, and the
//! session must come back as interrupted.
//!
//! The test re-runs its own binary as the child (env var NALIALIA_CRASH_DB).

use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};

use nalialia_store::{NewSegment, SessionKind, SessionStatus, Store};

const CHILD_ENV: &str = "NALIALIA_CRASH_DB";

/// Child half: only does anything when started by the parent below.
#[test]
fn crash_child_writer() {
    let Ok(path) = std::env::var(CHILD_ENV) else {
        return;
    };
    let store = Store::open(path.as_ref()).unwrap();
    let session = store
        .create_session(
            SessionKind::Live,
            "crash test",
            None,
            "2026-12-10T18:00:00Z",
        )
        .unwrap();
    let speaker = store.add_speaker(session, false, false).unwrap();
    for i in 0..=i64::MAX {
        store
            .append_segment(
                session,
                &NewSegment {
                    speaker_id: Some(speaker),
                    start_ms: i * 1000,
                    end_ms: i * 1000 + 900,
                    wall_clock: None,
                    lang: Some("uk".into()),
                    text: format!("рядок {i}"),
                },
            )
            .unwrap();
        // Reported only after append_segment returned, i.e. after the commit.
        println!("COMMITTED {i}");
    }
}

#[test]
fn killed_mid_session_keeps_every_committed_segment() {
    if std::env::var(CHILD_ENV).is_ok() {
        return; // we are the child; the other test does the work
    }
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("nalialia.db");

    let mut child = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "crash_child_writer",
            "--nocapture",
            "--test-threads=1",
        ])
        .env(CHILD_ENV, &db)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();

    // Let it commit a good number of segments, then kill it mid-stream.
    let mut last_committed: i64 = -1;
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    while let Some(Ok(line)) = lines.next() {
        if let Some(n) = line.strip_prefix("COMMITTED ") {
            last_committed = n.trim().parse().unwrap();
            if last_committed >= 200 {
                break;
            }
        }
    }
    child.kill().unwrap();
    child.wait().unwrap();
    assert!(last_committed >= 200, "child never got going");

    let store = Store::open(&db).unwrap();
    let recovered = store.recover_interrupted().unwrap();
    assert_eq!(recovered.len(), 1);
    assert_eq!(recovered[0].status, SessionStatus::Interrupted);

    let segments = store.segments(recovered[0].id).unwrap();
    // Everything reported as committed is there (a few more may have landed
    // between the report and the kill), in order and intact.
    assert!(
        segments.len() as i64 > last_committed,
        "lost data: {} segments on disk, child reported {}",
        segments.len(),
        last_committed + 1
    );
    for (i, s) in segments.iter().enumerate() {
        assert_eq!(s.start_ms, i as i64 * 1000);
        assert_eq!(s.text, format!("рядок {i}"));
    }
    // The search index survived too.
    assert_eq!(store.search("рядок", 1000).unwrap().len(), segments.len());
}
