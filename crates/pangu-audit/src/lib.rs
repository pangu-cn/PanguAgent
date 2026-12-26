//! 审计事后投影：只读 Journal，提供责任追溯与 `explain` 预览。
//!
//! - **承诺**：哈希链校验通过后才汇总；`ExplainReport` 与投影恒带 `derived: true`、`authoritative: false`，explain 另带 `advisory: true`。
//! - **不承诺**：不参与决策、不授权、不调用 ApprovalHandler、不执行插件；解释不能转换为 `VerifiedAction`。
//! - **不变量**：哈希链损坏整读失败；`explain` 永远只是事后预览，不是事前许可。
use pangu_agent::{
    evaluate_static_gates, GoalContract, Policy, RuleEvaluation, Sandbox, StaticGateInput,
};
use pangu_core::{BoundaryLayer, PanguError, ProjectionFlags, ResourceRequest, ToolSpec};
use pangu_journal::{verify_records, JournalRecord};
use serde::Serialize;

#[derive(Clone, Debug, Serialize)]
pub struct ExplainReport {
    #[serde(flatten)]
    flags: ProjectionFlags,
    advisory: bool,
    pub tool_name: String,
    pub would_reach_l4: bool,
    pub would_require_approval: bool,
    pub failed_layer: Option<BoundaryLayer>,
    pub reason: Option<String>,
    pub rule_trace: Vec<RuleEvaluation>,
    pub note: String,
}
impl ExplainReport {
    pub fn is_advisory(&self) -> bool {
        self.advisory
    }
    pub fn is_authoritative(&self) -> bool {
        self.flags.is_authoritative()
    }
}

pub fn explain_boundary(
    contract: &GoalContract,
    policy: &Policy,
    sandbox: &Sandbox,
    spec: &ToolSpec,
    resources: &ResourceRequest,
    plan_phase: bool,
) -> Result<ExplainReport, PanguError> {
    contract.validate_integrity()?;
    let gate = evaluate_static_gates(
        contract,
        policy,
        sandbox,
        &StaticGateInput {
            contract,
            spec,
            resources,
            plan_phase,
            policy_ask_extra: false,
        },
    );
    Ok(ExplainReport {
        flags: ProjectionFlags::derived(),
        advisory: true,
        tool_name: spec.name.clone(),
        would_reach_l4: gate.allowed_to_ask,
        would_require_approval: gate.requires_approval,
        failed_layer: gate.failed_layer,
        reason: gate.reason,
        rule_trace: gate.rule_trace,
        note: "advisory projection only; real runs re-evaluate Policy, Sandbox and Approval".into(),
    })
}

#[derive(Clone, Debug, Serialize)]
pub struct AuditSummary {
    #[serde(flatten)]
    pub flags: ProjectionFlags,
    pub head_sha256: String,
    pub record_count: usize,
    pub tool_finished: usize,
    pub tool_blocked: usize,
    pub total_tool_evidence: usize,
}

pub fn summarize_verified_records(records: &[JournalRecord]) -> Result<AuditSummary, PanguError> {
    let head = verify_records(records)?;
    let mut tool_finished = 0;
    let mut tool_blocked = 0;
    let mut total_tool_evidence = 0;
    for r in records {
        match &r.event {
            pangu_core::Event::ToolFinished {
                success,
                evidence_count,
                ..
            } if *success => {
                tool_finished += 1;
                total_tool_evidence += evidence_count;
            }
            pangu_core::Event::ToolBlocked { .. } => {
                tool_blocked += 1;
            }
            _ => {}
        }
    }
    Ok(AuditSummary {
        flags: ProjectionFlags::derived(),
        head_sha256: head,
        record_count: records.len(),
        tool_finished,
        tool_blocked,
        total_tool_evidence,
    })
}
