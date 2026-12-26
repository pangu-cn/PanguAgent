//! 世界模型与反事实预测：行动前记录假设、预期效果和置信度。
//!
//! - **承诺**：纯内存状态与预测结构，可回指证据来源。
//! - **不承诺**：预测不等于授权，不执行动作，不改 GoalContract。
//! - **不变量**：预测输出只作模型上下文，所有动作仍走 L1–L4。
use pangu_core::{Evidence, ToolCall};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct WorldState {
    pub facts: BTreeMap<String, String>,
    pub revision: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CounterfactualPrediction {
    pub tool_name: String,
    pub assumptions: Vec<String>,
    pub expected_outcomes: Vec<String>,
    pub confidence: f32,
    pub evidence: Vec<Evidence>,
}

#[derive(Default)]
pub struct WorldModel {
    state: WorldState,
}
impl WorldModel {
    pub fn state(&self) -> &WorldState {
        &self.state
    }
    pub fn observe(
        &mut self,
        key: impl Into<String>,
        value: impl Into<String>,
        evidence: &[Evidence],
    ) {
        if evidence.is_empty() {
            return;
        }
        self.state.facts.insert(key.into(), value.into());
        self.state.revision += 1;
    }
    pub fn predict(&self, call: &ToolCall) -> CounterfactualPrediction {
        CounterfactualPrediction {
            tool_name: call.name.clone(),
            assumptions: vec!["based only on observed evidence and current world state".into()],
            expected_outcomes: vec!["outcome must be verified by actual tool evidence".into()],
            confidence: 0.3,
            evidence: Vec::new(),
        }
    }
}
