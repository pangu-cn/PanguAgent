//! 受限子 Agent 委派与协作机制：父 contract 单向派生、预算钳制、深度 1、失败非致命。
//!
//! - **承诺**：子 contract 预算不超过父剩余预算，审批不放宽；`run_delegated` 把子运行失败封装为报告而非父错误。
//! - **不承诺**：不实现通用多智能体编排；委派深度超过 1 即拒绝；子不能继续委派。
//! - **不变量**：子事件使用同一 `EventSink`（同一 Journal）；子 contract 无法加宽 workspace roots。
use pangu_agent::{GoalContract, RunOutcome, RunStatus};
use pangu_core::{ApprovalMode, BudgetLimits};
use serde::{Deserialize, Serialize};
use std::future::Future;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DelegationRequest {
    pub objective: String,
    pub budget: BudgetLimits,
    pub approval_mode: ApprovalMode,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DelegationReport {
    pub success: bool,
    pub child_status: String,
    pub summary: String,
    pub child_cost_usd: f64,
    pub evidence: Vec<pangu_core::Evidence>,
}

pub fn derive_child_contract(
    parent: &GoalContract,
    req: &DelegationRequest,
    parent_depth: u8,
) -> Result<GoalContract, pangu_core::PanguError> {
    if parent_depth >= 1 {
        return Err(pangu_core::PanguError::Config(
            "delegation depth is limited to 1".into(),
        ));
    }
    let clamped = BudgetLimits {
        max_turns: req.budget.max_turns.min(parent.budget().max_turns),
        max_input_tokens: req
            .budget
            .max_input_tokens
            .min(parent.budget().max_input_tokens),
        max_output_tokens: req
            .budget
            .max_output_tokens
            .min(parent.budget().max_output_tokens),
        max_cost_usd: req.budget.max_cost_usd.min(parent.budget().max_cost_usd),
        max_wall_clock_secs: req
            .budget
            .max_wall_clock_secs
            .min(parent.budget().max_wall_clock_secs),
    };
    let approval = req.approval_mode.max(parent.approval_mode());
    parent.derive_child(&req.objective, clamped, approval)
}

pub async fn run_delegated<F, Fut>(
    parent: &GoalContract,
    req: &DelegationRequest,
    depth: u8,
    runner: F,
) -> DelegationReport
where
    F: FnOnce(GoalContract) -> Fut,
    Fut: Future<Output = Result<RunOutcome, pangu_core::PanguError>>,
{
    let child = match derive_child_contract(parent, req, depth) {
        Ok(c) => c,
        Err(e) => {
            return DelegationReport {
                success: false,
                child_status: "rejected".into(),
                summary: e.to_string(),
                child_cost_usd: 0.0,
                evidence: Vec::new(),
            }
        }
    };
    match runner(child).await {
        Ok(outcome) => DelegationReport {
            success: outcome.status == RunStatus::Complete,
            child_status: format!("{:?}", outcome.status).to_lowercase(),
            summary: outcome.reason,
            child_cost_usd: outcome.cost_usd,
            evidence: outcome.evidence,
        },
        Err(e) => DelegationReport {
            success: false,
            child_status: "error".into(),
            summary: e.to_string(),
            child_cost_usd: 0.0,
            evidence: Vec::new(),
        },
    }
}

#[derive(Clone, Copy, Debug, PartialEq, PartialOrd, Serialize, Deserialize)]
pub struct TrustScore(pub f32);

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NegotiationProposal {
    pub proposer: String,
    pub scope: Vec<String>,
    pub budget: BudgetLimits,
}
