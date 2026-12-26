use pangu_core::CheckpointId;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CheckpointBackend {
    Artifact,
    Git,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CheckpointConfig {
    pub enabled: bool,
    pub backend: CheckpointBackend,
    pub artifact_root: PathBuf,
    pub exclude_roots: Vec<String>,
    pub max_snapshot_bytes: u64,
}
impl Default for CheckpointConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            backend: CheckpointBackend::Artifact,
            artifact_root: PathBuf::from(".pangu/checkpoints"),
            exclude_roots: Vec::new(),
            max_snapshot_bytes: 256 * 1024 * 1024,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CheckpointRecord {
    pub checkpoint_id: CheckpointId,
    pub session_node_id: String,
    pub contract_digest: String,
    pub source_node: String,
    pub status: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct InspectReport {
    pub root: PathBuf,
    pub status: String,
    pub codes: Vec<String>,
    pub artifact_count: usize,
}

/// 只读检查：不创建目录、不修复、不删除、不重试。
pub fn inspect_artifact_root(root: impl AsRef<Path>) -> InspectReport {
    let root = root.as_ref().to_path_buf();
    if !root.exists() {
        return InspectReport {
            root,
            status: "unverifiable.missing_root".into(),
            codes: vec!["unverifiable.root_missing".into()],
            artifact_count: 0,
        };
    }
    let count = std::fs::read_dir(&root)
        .map(|it| it.filter_map(Result::ok).count())
        .unwrap_or(0);
    let stale = std::fs::read_dir(&root)
        .map(|it| {
            it.filter_map(Result::ok)
                .any(|e| e.file_name().to_string_lossy().contains("transaction.lock"))
        })
        .unwrap_or(false);
    if stale {
        InspectReport {
            root,
            status: "operator.stale_transaction_lock".into(),
            codes: vec!["operator.stale_transaction_lock".into()],
            artifact_count: count,
        }
    } else {
        InspectReport {
            root,
            status: "verified".into(),
            codes: Vec::new(),
            artifact_count: count,
        }
    }
}
