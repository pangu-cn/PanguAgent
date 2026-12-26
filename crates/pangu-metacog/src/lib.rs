//! 元认知监控：置信度、能力边界与求助建议。
//!
//! - **承诺**：只根据已记录证据、失败模式和记忆候选给出 Proceed / AskOperator / HandBack / Stop 建议。
//! - **不承诺**：建议不是授权，不改变 Policy、预算或审批模式。
//! - **不变量**：没有证据时不得输出高置信度完成建议。
use pangu_memory::MemoryQueue;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MetacogAdvice {
    Proceed,
    AskOperator,
    HandBack,
    Stop,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MetacogAssessment {
    pub confidence: f32,
    pub advice: MetacogAdvice,
    pub reasons: Vec<String>,
}

pub struct MetacogMonitor {
    low_confidence_threshold: f32,
}
impl Default for MetacogMonitor {
    fn default() -> Self {
        Self {
            low_confidence_threshold: 0.35,
        }
    }
}
impl MetacogMonitor {
    pub fn assess(
        &self,
        evidence_count: usize,
        recent_failures: usize,
        _memory: Option<&MemoryQueue>,
    ) -> MetacogAssessment {
        let mut reasons = Vec::new();
        let mut confidence: f32 = if evidence_count == 0 {
            0.2
        } else {
            (0.5 + evidence_count as f32 * 0.08).min(0.95)
        };
        if recent_failures > 0 {
            confidence = (confidence - recent_failures as f32 * 0.2).max(0.05);
            reasons.push(format!("{recent_failures} recent tool failures"));
        }
        let advice = if recent_failures >= 3 {
            MetacogAdvice::HandBack
        } else if confidence < self.low_confidence_threshold {
            reasons.push("confidence below threshold".into());
            MetacogAdvice::AskOperator
        } else {
            MetacogAdvice::Proceed
        };
        MetacogAssessment {
            confidence,
            advice,
            reasons,
        }
    }
}
