use pangu_core::{Event, EventSink, MemoryEventSink};
use pangu_journal::{read_and_verify, verify_records, Journal, JournalSink};

#[test]
fn hash_chain_detects_tampering_and_verify_returns_nothing_partial() {
    let mut j = Journal::new();
    j.append(Event::Note {
        message: "a".into(),
    })
    .unwrap();
    j.append(Event::Note {
        message: "b".into(),
    })
    .unwrap();
    assert!(verify_records(j.records()).is_ok());
    let mut tampered = j.records().to_vec();
    tampered[0].event = Event::Note {
        message: "forged".into(),
    };
    assert!(verify_records(&tampered).is_err());

    let dir = std::env::temp_dir().join(format!("pangu-journal-test-{}", pangu_core::RunId::new()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("journal.jsonl");
    let sink = JournalSink::create(&path, pangu_core::RunId::new()).unwrap();
    sink.emit(Event::Note {
        message: "persisted".into(),
    })
    .unwrap();
    assert_eq!(read_and_verify(&path).unwrap().len(), 1);
    std::fs::write(&path, b"{\"broken\":true}\n").unwrap();
    assert!(read_and_verify(&path).is_err());
    let _ = MemoryEventSink::default();
    std::fs::remove_dir_all(dir).ok();
}
