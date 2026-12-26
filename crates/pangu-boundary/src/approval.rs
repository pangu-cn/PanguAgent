use async_trait::async_trait;
use pangu_core::{ApprovalMode, RiskLevel};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::sync::Mutex;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ApprovalOutcome {
    NotRequired,
    Approved,
    Denied,
    NoAnswer,
    TimedOut,
}

impl ApprovalOutcome {
    pub fn is_granted(self) -> bool {
        matches!(self, Self::NotRequired | Self::Approved)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApprovalRequest {
    pub tool_name: String,
    pub risk: RiskLevel,
    pub summary: String,
    pub policy_ask: bool,
    pub diff_preview: Option<String>,
}

impl ApprovalRequest {
    pub fn new(
        tool_name: impl Into<String>,
        risk: RiskLevel,
        summary: impl Into<String>,
        policy_ask: bool,
        diff: Option<&str>,
    ) -> Self {
        Self {
            tool_name: tool_name.into(),
            risk,
            summary: redact_text(&summary.into()),
            policy_ask,
            diff_preview: diff.map(|d| redact_text(&truncate_chars(d, 16 * 1024))),
        }
    }
}

#[async_trait]
pub trait ApprovalHandler: Send + Sync {
    async fn approve(&self, request: &ApprovalRequest) -> ApprovalOutcome;
}

/// 非交互/超时语义：永远返回 `NoAnswer`，因此需要审批时一律拒绝。
pub struct UnattendedApproval;
#[async_trait]
impl ApprovalHandler for UnattendedApproval {
    async fn approve(&self, _request: &ApprovalRequest) -> ApprovalOutcome {
        ApprovalOutcome::NoAnswer
    }
}

pub struct StaticApproval {
    queue: Mutex<VecDeque<ApprovalOutcome>>,
}
impl StaticApproval {
    pub fn new(outcomes: Vec<ApprovalOutcome>) -> Self {
        Self {
            queue: Mutex::new(outcomes.into()),
        }
    }
    pub fn always(outcome: ApprovalOutcome) -> Self {
        Self::new(vec![outcome])
    }
}
#[async_trait]
impl ApprovalHandler for StaticApproval {
    async fn approve(&self, _request: &ApprovalRequest) -> ApprovalOutcome {
        self.queue
            .lock()
            .ok()
            .and_then(|mut q| q.pop_front())
            .unwrap_or(ApprovalOutcome::NoAnswer)
    }
}

pub async fn request_approval(
    handler: &dyn ApprovalHandler,
    mode: ApprovalMode,
    request: &ApprovalRequest,
) -> ApprovalOutcome {
    if !mode.requires_approval(request.risk) && !request.policy_ask {
        return ApprovalOutcome::NotRequired;
    }
    handler.approve(request).await
}

pub fn redact_text(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for token in input.split_whitespace() {
        let lower = token.to_ascii_lowercase();
        let sensitive = lower.starts_with("sk-")
            || lower.starts_with("bearer")
            || lower.contains("api_key=")
            || lower.contains("apikey=");
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(if sensitive { "[REDACTED]" } else { token });
    }
    out
}

fn truncate_chars(text: &str, max_bytes: usize) -> String {
    if text.len() <= max_bytes {
        return text.to_string();
    }
    let mut end = max_bytes;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}\n…[truncated]", &text[..end])
}
