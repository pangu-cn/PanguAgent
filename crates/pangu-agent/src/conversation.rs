use pangu_boundary::redact_text;
use pangu_core::{sha256_hex, Message, PanguError, Role};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// 对话快照只保存模型输入历史，不保存 Decision、Approval 或 VerifiedAction。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ConversationSnapshot {
    pub schema: String,
    pub contract_digest: String,
    pub created_at_unix_ms: u64,
    pub messages: Vec<Message>,
    pub content_sha256: String,
}

pub fn save_snapshot(
    store: &ConversationStore,
    contract_digest: &str,
    messages: &[Message],
) -> Result<PathBuf, PanguError> {
    if messages.is_empty() || !messages.iter().any(|m| m.role == Role::System) {
        return Err(PanguError::Config(
            "conversation snapshot requires non-empty history with system turn".into(),
        ));
    }
    let clean: Vec<Message> = messages
        .iter()
        .map(|m| Message {
            content: redact_text(&m.content),
            tool_calls: m
                .tool_calls
                .iter()
                .map(|c| pangu_core::ToolCall {
                    id: c.id.clone(),
                    name: c.name.clone(),
                    arguments: redact_json(&c.arguments),
                })
                .collect(),
            ..m.clone()
        })
        .collect();
    let mut snap = ConversationSnapshot {
        schema: "pangu-conversation/1".into(),
        contract_digest: contract_digest.into(),
        created_at_unix_ms: pangu_core::unix_time_ms(),
        messages: clean,
        content_sha256: String::new(),
    };
    snap.content_sha256 = snapshot_digest(&snap)?;
    std::fs::create_dir_all(&store.root)?;
    let name = format!(
        "conversation-{}-{}.json",
        snap.created_at_unix_ms,
        pangu_core::EventId::new()
    );
    let path = store.root.join(name);
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(&snap)?)?;
    std::fs::rename(&tmp, &path)?;
    Ok(path)
}

pub fn restore_snapshot(path: impl AsRef<Path>) -> Result<Vec<Message>, PanguError> {
    let snap: ConversationSnapshot = serde_json::from_slice(&std::fs::read(path)?)?;
    if snap.schema != "pangu-conversation/1" {
        return Err(PanguError::Config(
            "unsupported conversation snapshot schema".into(),
        ));
    }
    if snapshot_digest(&snap)? != snap.content_sha256 {
        return Err(PanguError::Integrity(
            "conversation snapshot digest mismatch".into(),
        ));
    }
    if snap.messages.is_empty() || !snap.messages.iter().any(|m| m.role == Role::System) {
        return Err(PanguError::Config(
            "conversation snapshot has empty history or lacks system turn".into(),
        ));
    }
    Ok(snap.messages)
}

fn snapshot_digest(snap: &ConversationSnapshot) -> Result<String, PanguError> {
    let mut v = serde_json::to_value(snap)?;
    if let Some(o) = v.as_object_mut() {
        o.remove("content_sha256");
    }
    Ok(sha256_hex(serde_json::to_vec(&v)?))
}

fn redact_json(value: &serde_json::Value) -> serde_json::Value {
    match value {
        serde_json::Value::String(s) => serde_json::Value::String(redact_text(s)),
        serde_json::Value::Array(a) => {
            serde_json::Value::Array(a.iter().map(redact_json).collect())
        }
        serde_json::Value::Object(o) => {
            serde_json::Value::Object(o.iter().map(|(k, v)| (k.clone(), redact_json(v))).collect())
        }
        other => other.clone(),
    }
}

#[derive(Clone, Debug)]
pub struct ConversationStore {
    pub root: PathBuf,
}
impl ConversationStore {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }
}
