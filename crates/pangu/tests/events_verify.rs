use pangu_core::{Event, EventSink, RunId};

#[test]
fn tampered_journal_produces_zero_output_bytes() {
    let dir = std::env::temp_dir().join(format!("pangu-cli-ev-{}", RunId::new()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("journal.jsonl");
    {
        let sink = pangu_journal::JournalSink::create(&path, RunId::new()).unwrap();
        sink.emit(Event::Note {
            message: "one".into(),
        })
        .unwrap();
        sink.emit(Event::Note {
            message: "two".into(),
        })
        .unwrap();
    }
    let verified = pangu_app::build_events_output(&path, true).unwrap();
    assert_eq!(verified.lines().count(), 2);
    assert!(verified.contains("\"derived\":true") && verified.contains("\"authoritative\":false"));

    let mut lines: Vec<String> = std::fs::read_to_string(&path)
        .unwrap()
        .lines()
        .map(str::to_string)
        .collect();
    lines[0] = lines[0].replace("one", "forged");
    std::fs::write(&path, format!("{}\n", lines.join("\n"))).unwrap();
    // 返回 Err 意味着调用方没有任何可打印前缀，不会把已读前 N 条输出到 stdout。
    assert!(pangu_app::build_events_output(&path, true).is_err());
    std::fs::remove_dir_all(dir).ok();
}
