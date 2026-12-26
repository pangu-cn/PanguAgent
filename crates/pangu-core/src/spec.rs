use crate::{EffectKind, Reversibility, RiskLevel};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Evidence {
    pub kind: String,
    pub summary: String,
    #[serde(default)]
    pub reference: Option<String>,
    #[serde(default)]
    pub digest: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ToolExecutionResult {
    pub success: bool,
    pub content: String,
    #[serde(default)]
    pub evidence: Vec<Evidence>,
}

impl ToolExecutionResult {
    pub fn ok(content: impl Into<String>, evidence: Vec<Evidence>) -> Self {
        Self {
            success: true,
            content: content.into(),
            evidence,
        }
    }
    pub fn error(content: impl Into<String>) -> Self {
        Self {
            success: false,
            content: content.into(),
            evidence: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ToolSpec {
    pub name: String,
    pub description: String,
    pub parameters: serde_json::Value,
    pub risk: RiskLevel,
    pub effects: Vec<EffectKind>,
    pub reversibility: Reversibility,
    #[serde(default)]
    pub capabilities: Vec<String>,
}
