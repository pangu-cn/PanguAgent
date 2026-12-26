use pangu_boundary::{ApprovalOutcome, GateDecision};
use pangu_core::{PanguError, ToolCall};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// 已通过 L1–L3 与 L4 的执行凭证。字段私有，模型无法构造或反序列化。
#[derive(Debug)]
pub struct VerifiedAction {
    call: ToolCall,
    contract_digest: String,
    workspace_root: PathBuf,
    gate: GateDecision,
    approval: ApprovalOutcome,
    issued_at_unix_ms: u64,
}

/// 跨进程/FFI 传输投影：只能从已存在的 `VerifiedAction` 导出，不能转回 `VerifiedAction`。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VerifiedActionEnvelope {
    pub tool_call_id: String,
    pub tool_name: String,
    pub arguments_json: String,
    pub contract_digest: String,
    pub workspace_root: String,
    pub gate_summary: String,
    pub issued_at_unix_ms: u64,
}

impl VerifiedAction {
    /// 宿主内部入口。架构约定：只允许 `pangu-agent` 在运行循环中调用。
    #[doc(hidden)]
    pub fn issue(
        call: ToolCall,
        gate: GateDecision,
        approval: ApprovalOutcome,
        contract_digest: impl Into<String>,
        workspace_root: PathBuf,
    ) -> Result<Self, PanguError> {
        if !gate.allowed_to_ask || gate.failed_layer.is_some() {
            return Err(PanguError::BoundaryDenied {
                layer: "static".into(),
                reason: "static gates did not pass".into(),
            });
        }
        if !approval.is_granted() {
            return Err(PanguError::ApprovalDenied(
                "approval outcome is not an explicit grant".into(),
            ));
        }
        Ok(Self {
            call,
            contract_digest: contract_digest.into(),
            workspace_root,
            gate,
            approval,
            issued_at_unix_ms: pangu_core::unix_time_ms(),
        })
    }

    pub fn call(&self) -> &ToolCall {
        &self.call
    }
    pub fn contract_digest(&self) -> &str {
        &self.contract_digest
    }
    pub fn workspace_root(&self) -> &Path {
        &self.workspace_root
    }
    pub fn gate(&self) -> &GateDecision {
        &self.gate
    }
    pub fn approval(&self) -> ApprovalOutcome {
        self.approval
    }

    pub fn envelope(&self) -> VerifiedActionEnvelope {
        VerifiedActionEnvelope {
            tool_call_id: self.call.id.to_string(),
            tool_name: self.call.name.clone(),
            arguments_json: self.call.arguments.to_string(),
            contract_digest: self.contract_digest.clone(),
            workspace_root: self.workspace_root.to_string_lossy().into_owned(),
            gate_summary: format!(
                "status={:?}; approval={:?}",
                self.gate.status, self.approval
            ),
            issued_at_unix_ms: self.issued_at_unix_ms,
        }
    }
}
