use crate::util::*;
use async_trait::async_trait;
use pangu_boundary::redact_text;
use pangu_core::{
    EffectKind, PanguError, ResourceRequest, Reversibility, RiskLevel, ToolCall,
    ToolExecutionResult, ToolSpec,
};
use pangu_plugin::{ToolExecutor, VerifiedAction};
use serde_json::json;

#[derive(Default)]
pub struct CommitLintTool;
#[async_trait]
impl ToolExecutor for CommitLintTool {
    fn specs(&self) -> Vec<ToolSpec> {
        vec![closed_spec(
            "commit_lint",
            "Deterministically lint a commit message draft without file I/O",
            RiskLevel::ReadOnly,
            vec![EffectKind::NoEffect],
            Reversibility::Reversible,
            schema_properties(json!({"message":{"type":"string"}}), &["message"]),
            vec!["text:lint"],
        )]
    }
    fn assess(&self, call: &ToolCall) -> Result<ResourceRequest, PanguError> {
        req_string(&call.arguments, "message")?;
        Ok(ResourceRequest::default())
    }
    async fn execute(&self, action: &VerifiedAction) -> ToolExecutionResult {
        let message = action
            .call()
            .arguments
            .get("message")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let header = message.lines().next().unwrap_or("");
        let ok = header.len() <= 72
            && header.contains(':')
            && !header.starts_with(':')
            && !header.ends_with(':');
        if ok {
            ToolExecutionResult::ok(
                "commit header passes length and type: summary shape",
                sha_evidence(
                    "commit-lint:pass",
                    "header <=72 chars and type: summary".into(),
                    message.as_bytes(),
                ),
            )
        } else {
            ToolExecutionResult::error(
                "commit header must be `type: summary` and at most 72 characters",
            )
        }
    }
}

#[derive(Default)]
pub struct RedactTool;
#[async_trait]
impl ToolExecutor for RedactTool {
    fn specs(&self) -> Vec<ToolSpec> {
        vec![closed_spec(
            "redact",
            "Apply the runtime secret redactor and report text for operator inspection",
            RiskLevel::ReadOnly,
            vec![EffectKind::NoEffect],
            Reversibility::Reversible,
            schema_properties(json!({"text":{"type":"string"}}), &["text"]),
            vec!["text:redact"],
        )]
    }
    fn assess(&self, call: &ToolCall) -> Result<ResourceRequest, PanguError> {
        req_string(&call.arguments, "text")?;
        Ok(ResourceRequest::default())
    }
    async fn execute(&self, action: &VerifiedAction) -> ToolExecutionResult {
        let input = action
            .call()
            .arguments
            .get("text")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let output = redact_text(input);
        ToolExecutionResult::ok(
            output,
            vec![pangu_core::Evidence {
                kind: "redaction:applied".into(),
                summary: "no hit is not proof of absence".into(),
                reference: None,
                digest: None,
            }],
        )
    }
}
