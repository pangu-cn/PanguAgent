use crate::util::*;
use async_trait::async_trait;
use pangu_core::{
    EffectKind, PanguError, ResourceRequest, Reversibility, RiskLevel, ToolCall,
    ToolExecutionResult, ToolSpec,
};
use pangu_plugin::{ToolExecutor, VerifiedAction};
use serde_json::json;

struct BrowserSpecTool {
    spec: ToolSpec,
}

#[async_trait]
impl ToolExecutor for BrowserSpecTool {
    fn specs(&self) -> Vec<ToolSpec> {
        vec![self.spec.clone()]
    }
    fn assess(&self, _call: &ToolCall) -> Result<ResourceRequest, PanguError> {
        Ok(ResourceRequest {
            hosts: vec!["browser-session.invalid".into()],
            effects: self.spec.effects.clone(),
            ..Default::default()
        })
    }
    async fn execute(&self, _action: &VerifiedAction) -> ToolExecutionResult {
        ToolExecutionResult::error("browser CDP runtime not linked in scaffold")
    }
}

pub fn browser_tools(enabled: bool) -> Vec<std::sync::Arc<dyn ToolExecutor>> {
    if !enabled {
        return Vec::new();
    }
    let specs = [
        closed_spec(
            "browser_open",
            "Open a browser page through the operator browser session",
            RiskLevel::NeedsHuman,
            vec![EffectKind::ExternalRead],
            Reversibility::Reversible,
            schema_properties(json!({"url":{"type":"string"}}), &["url"]),
            vec!["browser:navigate"],
        ),
        closed_spec(
            "browser_read",
            "Read visible text from the current browser page",
            RiskLevel::ReadOnly,
            vec![EffectKind::NoEffect],
            Reversibility::Reversible,
            schema_properties(json!({}), &[]),
            vec!["browser:read"],
        ),
        closed_spec(
            "browser_screenshot",
            "Save a bounded screenshot into the workspace copy",
            RiskLevel::Reversible,
            vec![EffectKind::Workspace],
            Reversibility::Reversible,
            schema_properties(json!({"path":{"type":"string"}}), &["path"]),
            vec!["browser:screenshot"],
        ),
        closed_spec(
            "browser_click",
            "Click a page control causing an external mutation on an external server",
            RiskLevel::NeedsHuman,
            vec![EffectKind::ExternalMutation],
            Reversibility::Irreversible,
            schema_properties(json!({"selector":{"type":"string"}}), &["selector"]),
            vec!["browser:mutate"],
        ),
        closed_spec(
            "browser_type",
            "Type into a page field causing an external mutation on an external server",
            RiskLevel::NeedsHuman,
            vec![EffectKind::ExternalMutation],
            Reversibility::Irreversible,
            schema_properties(
                json!({"selector":{"type":"string"},"text":{"type":"string"}}),
                &["selector", "text"],
            ),
            vec!["browser:mutate"],
        ),
    ];
    specs
        .into_iter()
        .map(|spec| {
            std::sync::Arc::new(BrowserSpecTool { spec }) as std::sync::Arc<dyn ToolExecutor>
        })
        .collect()
}
