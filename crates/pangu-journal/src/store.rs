use crate::{compute_record_hash, GENESIS_HASH};
use pangu_core::{sha256_hex, Event, EventId, EventSink, PanguError, RunId};
use serde::{Deserialize, Serialize};
use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct JournalRecord {
    pub seq: u64,
    pub event_id: EventId,
    pub run_id: RunId,
    pub recorded_at_unix_ms: u64,
    pub prev_hash: String,
    pub sha256: String,
    pub event: Event,
}

pub fn verify_records(records: &[JournalRecord]) -> Result<String, PanguError> {
    let mut prev = GENESIS_HASH.to_string();
    for (idx, record) in records.iter().enumerate() {
        if record.seq != idx as u64 + 1 {
            return Err(PanguError::Integrity(format!(
                "non-contiguous seq at index {idx}: {}",
                record.seq
            )));
        }
        if record.prev_hash != prev {
            return Err(PanguError::Integrity(format!(
                "prev_hash mismatch at seq {}",
                record.seq
            )));
        }
        let expected = compute_record_hash(record)?;
        if expected != record.sha256 {
            return Err(PanguError::Integrity(format!(
                "sha256 mismatch at seq {}",
                record.seq
            )));
        }
        prev = record.sha256.clone();
    }
    Ok(if records.is_empty() {
        GENESIS_HASH.to_string()
    } else {
        prev
    })
}

#[derive(Debug, Default)]
pub struct Journal {
    records: Vec<JournalRecord>,
    run_id: RunId,
}

impl Journal {
    pub fn new() -> Self {
        Self {
            records: Vec::new(),
            run_id: RunId::new(),
        }
    }
    pub fn for_run(run_id: RunId) -> Self {
        Self {
            records: Vec::new(),
            run_id,
        }
    }
    pub fn records(&self) -> &[JournalRecord] {
        &self.records
    }
    pub fn head_hash(&self) -> &str {
        self.records
            .last()
            .map(|r| r.sha256.as_str())
            .unwrap_or(GENESIS_HASH)
    }

    pub fn append(&mut self, event: Event) -> Result<JournalRecord, PanguError> {
        let mut record = JournalRecord {
            seq: self.records.len() as u64 + 1,
            event_id: EventId::new(),
            run_id: self.run_id.clone(),
            recorded_at_unix_ms: pangu_core::unix_time_ms(),
            prev_hash: self.head_hash().to_string(),
            sha256: String::new(),
            event,
        };
        record.sha256 = compute_record_hash(&record)?;
        self.records.push(record.clone());
        Ok(record)
    }
}

pub fn read_and_verify(path: impl AsRef<Path>) -> Result<Vec<JournalRecord>, PanguError> {
    let file = File::open(path)?;
    let mut records = Vec::new();
    for line in BufReader::new(file).lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        records.push(serde_json::from_str::<JournalRecord>(&line)?);
    }
    verify_records(&records)?;
    Ok(records)
}

pub struct JournalSink {
    journal: Mutex<Journal>,
    path: PathBuf,
}

impl JournalSink {
    pub fn create(path: impl Into<PathBuf>, run_id: RunId) -> Result<Self, PanguError> {
        let path = path.into();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        OpenOptions::new().create(true).append(true).open(&path)?;
        Ok(Self {
            journal: Mutex::new(Journal::for_run(run_id)),
            path,
        })
    }
    pub fn records(&self) -> Vec<JournalRecord> {
        self.journal
            .lock()
            .map(|j| j.records().to_vec())
            .unwrap_or_default()
    }
    pub fn head_sha256(&self) -> String {
        self.journal
            .lock()
            .map(|j| j.head_hash().to_string())
            .unwrap_or_default()
    }
    /// 供只读导出计算文件摘要，不改变审计权威语义。
    pub fn file_sha256(&self) -> Result<Option<String>, PanguError> {
        if !self.path.exists() {
            return Ok(None);
        }
        Ok(Some(sha256_hex(std::fs::read(&self.path)?)))
    }
}

impl EventSink for JournalSink {
    fn emit(&self, event: Event) -> Result<(), PanguError> {
        let record = {
            let mut journal = self
                .journal
                .lock()
                .map_err(|_| PanguError::Integrity("journal poisoned".into()))?;
            journal.append(event)?
        };
        let mut line = serde_json::to_vec(&record)?;
        line.push(b'\n');
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)?;
        file.write_all(&line)?;
        file.sync_data()?;
        Ok(())
    }
}
