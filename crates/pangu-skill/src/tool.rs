use crate::package::{read_skill_text, verify_package};
use async_trait::async_trait;
use pangu_core::{
    sha256_hex, EffectKind, PanguError, ResourceRequest, Reversibility, RiskLevel, ToolCall,
    ToolExecutionResult, ToolSpec,
};
use pangu_plugin::{ToolExecutor, VerifiedAction};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// 只读 Skill 读取器：skill 目录是宿主可信注册表路径，不接受模型提供的文件路径。
pub struct ReadSkillTool {
    skills: BTreeMap<String, PathBuf>,
}

impl ReadSkillTool {
    pub fn load_from_root(root: impl AsRef<Path>, enabled: bool) -> Result<Self, PanguError> {
        let mut skills = BTreeMap::new();
        if enabled {
            for entry in std::fs::read_dir(root)? {
                let entry = entry?;
                if entry.file_type()?.is_dir() {
                    if let Ok(manifest) = verify_package(entry.path()) {
                        skills.insert(manifest.name, entry.path());
                    }
                }
            }
        }
        Ok(Self { skills })
    }

    pub fn read_for_operator(&self, name: &str) -> Result<String, PanguError> {
        let dir = self
            .skills
            .get(name)
            .ok_or_else(|| PanguError::Config(format!("unknown or unverified skill {name}")))?;
        read_skill_text(dir, 256 * 1024)
    }
}

#[async_trait]
impl ToolExecutor for ReadSkillTool {
    fn specs(&self) -> Vec<ToolSpec> {
        vec![ToolSpec {
            name: "read_skill".into(),
            description:
                "Read the verified text instructions of an operator-installed skill template".into(),
            parameters: serde_json::json!({"type":"object","properties":{"name":{"type":"string"}},"required":["name"],"additionalProperties":false}),
            risk: RiskLevel::ReadOnly,
            effects: vec![EffectKind::NoEffect],
            reversibility: Reversibility::Reversible,
            capabilities: vec!["skill:read-verified".into()],
        }]
    }
    fn assess(&self, call: &ToolCall) -> Result<ResourceRequest, PanguError> {
        let name = call
            .arguments
            .get("name")
            .and_then(|v| v.as_str())
            .ok_or_else(|| PanguError::Config("skill name required".into()))?;
        if !self.skills.contains_key(name) {
            return Err(PanguError::PluginRejected(format!(
                "skill {name} not in verified registry"
            )));
        }
        Ok(ResourceRequest::default())
    }
    async fn execute(&self, action: &VerifiedAction) -> ToolExecutionResult {
        let name = action
            .call()
            .arguments
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        match self.read_for_operator(name) {
            Ok(text) => {
                let digest = sha256_hex(text.as_bytes());
                ToolExecutionResult::ok(
                    text,
                    vec![pangu_core::Evidence {
                        kind: "skill:verified".into(),
                        summary: format!("read verified skill {name}"),
                        reference: None,
                        digest: Some(digest),
                    }],
                )
            }
            Err(e) => ToolExecutionResult::error(e.to_string()),
        }
    }
}
