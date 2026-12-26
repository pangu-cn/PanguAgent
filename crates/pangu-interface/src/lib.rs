//! 人机接口：透明度调节、低打扰通知和单次审批语义。
//!
//! - **承诺**：审批模态只有“拒绝 / 允许一次”，关闭窗口视为拒绝，超时 fail closed；常规只读动作可低打扰汇总。
//! - **不承诺**：不提供“全部允许”；不把界面点击写成永久 Policy；界面消费的是派生审计摘要。
//! - **不变量**：`NoAnswer`、超时和关闭窗口永不转换为同意；单次批准不泄漏到下一动作。
use async_trait::async_trait;
use pangu_agent::{ApprovalHandler, ApprovalOutcome, ApprovalRequest};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Transparency {
    Minimal,
    Balanced,
    Verbose,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Notice {
    title: String,
    body: String,
    important: bool,
    derived: bool,
    authoritative: bool,
}

pub trait NoticeChannel: Send + Sync {
    fn present(&self, notice: Notice);
}

pub fn summarize_projection(
    summary: &pangu_audit::AuditSummary,
    transparency: Transparency,
) -> Notice {
    let important = summary.tool_blocked > 0;
    let body = match transparency {
        Transparency::Minimal => format!(
            "{} 次成功执行，{} 次拦截",
            summary.tool_finished, summary.tool_blocked
        ),
        Transparency::Balanced | Transparency::Verbose => format!(
            "Journal head {}，共 {} 条记录，证据 {} 项；此摘要为派生投影，非审计权威",
            &summary.head_sha256[..12.min(summary.head_sha256.len())],
            summary.record_count,
            summary.total_tool_evidence
        ),
    };
    Notice {
        title: "Pangu 审计摘要（投影）".into(),
        body,
        important,
        derived: true,
        authoritative: false,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PromptResolution {
    Reject,
    AllowOnce,
    WindowClosed,
    TimedOut,
}

impl PromptResolution {
    pub fn into_outcome(self) -> ApprovalOutcome {
        match self {
            Self::Reject | Self::WindowClosed => ApprovalOutcome::Denied,
            Self::AllowOnce => ApprovalOutcome::Approved,
            Self::TimedOut => ApprovalOutcome::TimedOut,
        }
    }
}

pub struct InteractiveApprovalBridge {
    prompt: Arc<dyn Fn(ApprovalRequest) -> PromptResolution + Send + Sync>,
}
impl InteractiveApprovalBridge {
    pub fn new(
        prompt: impl Fn(ApprovalRequest) -> PromptResolution + Send + Sync + 'static,
    ) -> Self {
        Self {
            prompt: Arc::new(prompt),
        }
    }
}
#[async_trait]
impl ApprovalHandler for InteractiveApprovalBridge {
    async fn approve(&self, request: &ApprovalRequest) -> ApprovalOutcome {
        (self.prompt)(request.clone()).into_outcome()
    }
}
