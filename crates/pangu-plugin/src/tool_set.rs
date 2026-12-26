use crate::{validate_tool_spec, ToolExecutor};
use pangu_core::{PanguError, ToolSpec};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub trait ExecutionEnvironment: Send + Sync {
    fn workspace_root(&self) -> &Path;
}

/// 已注册静态/动态插件的冻结目录。构造后只读，天然满足 contract 冻结插件集。
pub struct ToolSet {
    tools: BTreeMap<String, (ToolSpec, Arc<dyn ToolExecutor>)>,
    frozen_names: Vec<String>,
    environment: Option<Arc<dyn ExecutionEnvironment>>,
}

impl ToolSet {
    pub fn new(plugins: Vec<Arc<dyn ToolExecutor>>) -> Result<Self, PanguError> {
        let mut tools: BTreeMap<String, (ToolSpec, Arc<dyn ToolExecutor>)> = BTreeMap::new();
        let mut names = BTreeSet::new();
        for plugin in &plugins {
            let specs = plugin.specs();
            if specs.is_empty() {
                return Err(PanguError::InvalidSpec("plugin exported zero specs".into()));
            }
            for spec in specs {
                validate_tool_spec(&spec)?;
                if !names.insert(spec.name.clone()) {
                    return Err(PanguError::InvalidSpec(format!(
                        "duplicate tool name {}",
                        spec.name
                    )));
                }
                tools.insert(spec.name.clone(), (spec, Arc::clone(plugin)));
            }
        }
        Ok(Self {
            tools,
            frozen_names: names.into_iter().collect(),
            environment: None,
        })
    }

    pub fn with_executor(
        mut self,
        environment: Arc<dyn ExecutionEnvironment>,
    ) -> Result<Self, PanguError> {
        if self.environment.is_some() {
            return Err(PanguError::Config(
                "ToolSet environment already bound".into(),
            ));
        }
        self.environment = Some(environment);
        Ok(self)
    }

    pub fn specs(&self) -> Vec<ToolSpec> {
        self.frozen_names
            .iter()
            .filter_map(|n| self.tools.get(n).map(|v| v.0.clone()))
            .collect()
    }
    pub fn frozen_names(&self) -> &[String] {
        &self.frozen_names
    }
    pub fn get_spec(&self, name: &str) -> Option<ToolSpec> {
        self.tools.get(name).map(|v| v.0.clone())
    }
    pub fn executor_for(&self, name: &str) -> Option<Arc<dyn ToolExecutor>> {
        self.tools.get(name).map(|v| Arc::clone(&v.1))
    }
    pub fn environment(&self) -> Option<&dyn ExecutionEnvironment> {
        self.environment.as_deref()
    }
    pub fn contains(&self, name: &str) -> bool {
        self.tools.contains_key(name)
    }
    pub fn len(&self) -> usize {
        self.tools.len()
    }
    pub fn is_empty(&self) -> bool {
        self.tools.is_empty()
    }
    pub fn paths_for_display(&self) -> Vec<PathBuf> {
        self.environment
            .as_ref()
            .map(|e| vec![e.workspace_root().to_path_buf()])
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pangu_core::{EffectKind, Reversibility, RiskLevel};
    #[test]
    fn open_schema_is_rejected() {
        let s = ToolSpec {
            name: "open".into(),
            description: "a sufficiently detailed description".into(),
            parameters: serde_json::json!({"type":"object"}),
            risk: RiskLevel::ReadOnly,
            effects: vec![EffectKind::NoEffect],
            reversibility: Reversibility::Reversible,
            capabilities: vec![],
        };
        assert!(validate_tool_spec(&s).is_err());
    }
}
