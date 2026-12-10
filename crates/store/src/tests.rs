use super::*;

const T0: &str = "2026-12-10T18:00:00Z";

fn seg(speaker: Option<Id>, start: i64, text: &str) -> NewSegment {
    NewSegment {
        speaker_id: speaker,
        start_ms: start,
        end_ms: start + 1500,
        wall_clock: None,
        lang: Some("uk".into()),
        text: text.into(),
    }
}

fn live_session(store: &Store) -> Id {
    store
        .create_session(SessionKind::Live, "Планування", None, T0)
        .unwrap()
}

#[test]
fn speakers_are_numbered_and_me_is_separate() {
    let s = Store::open_in_memory().unwrap();
    let id = live_session(&s);
    let me = s.add_speaker(id, true, false).unwrap();
    let a = s.add_speaker(id, false, false).unwrap();
    let b = s.add_speaker(id, false, true).unwrap();
    let speakers = s.speakers(id).unwrap();
    assert_eq!(speakers.len(), 3);
    assert_eq!(
        (speakers[0].id, speakers[0].is_me, speakers[0].number),
        (me, true, 0)
    );
    assert_eq!((speakers[1].id, speakers[1].number), (a, 1));
    assert_eq!(
        (speakers[2].id, speakers[2].number, speakers[2].provisional),
        (b, 2, true)
    );
}

#[test]
fn rename_applies_to_every_line_and_blank_restores_generic_label() {
    let s = Store::open_in_memory().unwrap();
    let id = live_session(&s);
    let a = s.add_speaker(id, false, false).unwrap();
    s.append_segment(id, &seg(Some(a), 0, "привіт")).unwrap();
    s.append_segment(id, &seg(Some(a), 2000, "як справи"))
        .unwrap();
    s.rename_speaker(a, Some("  Анна ")).unwrap();
    assert_eq!(s.speakers(id).unwrap()[0].name.as_deref(), Some("Анна"));
    // Every segment points at the speaker, so both lines now read "Анна".
    assert!(
        s.segments(id)
            .unwrap()
            .iter()
            .all(|x| x.speaker_id == Some(a))
    );
    s.rename_speaker(a, Some("   ")).unwrap();
    assert_eq!(s.speakers(id).unwrap()[0].name, None);
}

#[test]
fn edit_keeps_timecodes_and_original_text() {
    let s = Store::open_in_memory().unwrap();
    let id = live_session(&s);
    let x = s
        .append_segment(id, &seg(None, 4200, "місячна гора"))
        .unwrap();
    s.edit_segment_text(x, "місячна кора").unwrap();
    let got = &s.segments(id).unwrap()[0];
    assert_eq!((got.start_ms, got.end_ms), (4200, 5700));
    assert_eq!(got.text, "місячна кора");
    assert_eq!(got.original_text, "місячна гора");
    assert!(got.edited);
    // Editing back to the original clears the flag.
    s.edit_segment_text(x, "місячна гора").unwrap();
    assert!(!s.segments(id).unwrap()[0].edited);
}

#[test]
fn reassign_moves_one_line_and_merge_moves_all() {
    let s = Store::open_in_memory().unwrap();
    let id = live_session(&s);
    let a = s.add_speaker(id, false, false).unwrap();
    let b = s.add_speaker(id, false, true).unwrap();
    let l1 = s.append_segment(id, &seg(Some(a), 0, "один")).unwrap();
    let l2 = s.append_segment(id, &seg(Some(a), 2000, "два")).unwrap();
    let l3 = s.append_segment(id, &seg(Some(b), 4000, "три")).unwrap();

    s.reassign_segment(l2, Some(b)).unwrap();
    let by_id =
        |segs: Vec<Segment>, l: Id| segs.into_iter().find(|x| x.id == l).unwrap().speaker_id;
    assert_eq!(by_id(s.segments(id).unwrap(), l1), Some(a));
    assert_eq!(by_id(s.segments(id).unwrap(), l2), Some(b));

    s.merge_speakers(b, a).unwrap();
    assert!(
        s.segments(id)
            .unwrap()
            .iter()
            .all(|x| x.speaker_id == Some(a))
    );
    assert_eq!(s.speakers(id).unwrap().len(), 1);
    let _ = l3;
}

#[test]
fn search_finds_prefixes_across_sessions_and_tracks_edits() {
    let s = Store::open_in_memory().unwrap();
    let one = live_session(&s);
    let two = s
        .create_session(
            SessionKind::File,
            "Інтерв'ю",
            Some("/tmp/a.mp4"),
            "2026-12-11T09:00:00Z",
        )
        .unwrap();
    s.append_segment(one, &seg(None, 0, "Наступна сесія в п'ятницю"))
        .unwrap();
    let x = s
        .append_segment(two, &seg(None, 1000, "We ship on Friday"))
        .unwrap();
    s.append_segment(two, &seg(None, 3000, "Обговорили бюджет"))
        .unwrap();

    let hits = s.search("сесі", 10).unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].session_id, one);
    assert!(hits[0].snippet.contains("[сесія]"), "{}", hits[0].snippet);

    assert_eq!(s.search("friday", 10).unwrap()[0].segment_id, x);
    // Every word must match.
    assert!(s.search("ship бюджет", 10).unwrap().is_empty());
    // Quotes and operators in user input don't break the query.
    assert!(s.search("\"\" AND OR (", 10).is_ok());
    assert!(s.search("   ", 10).unwrap().is_empty());

    // Edits are reindexed.
    s.edit_segment_text(x, "We ship on Monday").unwrap();
    assert!(s.search("friday", 10).unwrap().is_empty());
    assert_eq!(s.search("monday", 10).unwrap().len(), 1);
}

#[test]
fn deleting_a_session_removes_its_lines_from_search() {
    let s = Store::open_in_memory().unwrap();
    let id = live_session(&s);
    s.add_speaker(id, false, false).unwrap();
    s.append_segment(id, &seg(None, 0, "секретний план"))
        .unwrap();
    s.delete_session(id).unwrap();
    assert!(s.search("секретний", 10).unwrap().is_empty());
    assert!(s.sessions().unwrap().is_empty());
    assert!(matches!(
        s.session(id),
        Err(StoreError::NotFound("session", _))
    ));
}

#[test]
fn interrupted_sessions_are_recovered_once() {
    let s = Store::open_in_memory().unwrap();
    let live = live_session(&s);
    let done = s
        .create_session(SessionKind::File, "Готово", None, T0)
        .unwrap();
    s.set_session_status(done, SessionStatus::Done, Some("2026-12-10T19:00:00Z"))
        .unwrap();
    let recovered = s.recover_interrupted().unwrap();
    assert_eq!(recovered.len(), 1);
    assert_eq!(recovered[0].id, live);
    assert_eq!(recovered[0].status, SessionStatus::Interrupted);
    assert!(s.recover_interrupted().unwrap().is_empty());
    assert_eq!(
        s.session(done).unwrap().ended_at.as_deref(),
        Some("2026-12-10T19:00:00Z")
    );
}

#[test]
fn settings_round_trip() {
    let s = Store::open_in_memory().unwrap();
    assert_eq!(s.setting("timecodes").unwrap(), None);
    s.set_setting("timecodes", "since_start").unwrap();
    s.set_setting("timecodes", "clock").unwrap();
    assert_eq!(s.setting("timecodes").unwrap().as_deref(), Some("clock"));
}

#[test]
fn reopening_a_file_keeps_data_and_newer_schema_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("nalialia.db");
    {
        let s = Store::open(&path).unwrap();
        let id = live_session(&s);
        s.append_segment(id, &seg(None, 0, "зберігається")).unwrap();
    }
    let s = Store::open(&path).unwrap();
    assert_eq!(s.search("зберігається", 5).unwrap().len(), 1);
    drop(s);

    let conn = rusqlite::Connection::open(&path).unwrap();
    conn.pragma_update(None, "user_version", 99).unwrap();
    drop(conn);
    assert!(matches!(
        Store::open(&path),
        Err(StoreError::TooNew { found: 99, .. })
    ));
}
