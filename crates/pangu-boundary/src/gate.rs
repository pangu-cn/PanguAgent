use crate::{Policy, PolicyAction, PolicyDecision, RuleEvaluation, Sandbox, SandboxDecision};
use pangu_core::{BoundaryLayer, ResourceRequest, ToolSpec};
use pangu_goal::GoalContract;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GateStatus {
    Pass,
    Ask,
    Deny,
}

#[derive(Clone, Debug)]
pub struct StaticGateInput<'a> {
    pub contract: &'a GoalContract,
    pub spec: &'a ToolSpec,
    pub resources: &'a ResourceRequest,
    pub plan_phase: bool,
    pub policy_ask_extra: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GateDecision {
    pub status: GateStatus,
    pub allowed_to_ask: bool,
    pub requires_approval: bool,
    pub failed_layer: Option<BoundaryLayer>,
    pub reason: Option<String>,
    pub policy: PolicyDecision,
    pub sandbox: SandboxDecision,
    pub rule_trace: Vec<RuleEvaluation>,
}

pub fn evaluate_static_gates(
    contract: &GoalContract,
    policy: &Policy,
    sandbox: &Sandbox,
    input: &StaticGateInput<'_>,
) -> GateDecision {
    let policy_decision = policy.evaluate(input.spec, input.resources, contract.workspace_root());
    // L1：风险/效果声明一致性 + plan 阶段只读。
    if input.spec.risk == pangu_core::RiskLevel::ReadOnly
        && input
            .spec
            .effects
            .iter()
            .any(|e| *e != pangu_core::EffectKind::NoEffect)
    {
        return GateDecision::deny(
            BoundaryLayer::L1,
            "read_only tool declared non-no-effect capability".into(),
            policy_decision,
        );
    }
    if input.plan_phase && input.spec.risk > pangu_core::RiskLevel::ReadOnly {
        return GateDecision::deny(
            BoundaryLayer::L1,
            "plan phase is read-only; call begin_act to request act phase".into(),
            policy_decision,
        );
    }
    if policy_decision.outcome == PolicyAction::Deny {
        return GateDecision::deny(
            BoundaryLayer::L2,
            "policy denied (deny-first or no matching rule)".into(),
            policy_decision,
        );
    }
    let sandbox_decision = sandbox.check(input.resources);
    if !sandbox_decision.allowed {
        let reason = sandbox_decision
            .reason
            .clone()
            .unwrap_or_else(|| "sandbox rejected".into());
        let mut denied = GateDecision::deny(BoundaryLayer::L3, reason, policy_decision);
        denied.sandbox = sandbox_decision;
        return denied;
    }
    let requires_approval = input
        .contract
        .approval_mode()
        .requires_approval(input.spec.risk)
        || policy_decision.outcome == PolicyAction::Ask
        || input.policy_ask_extra;
    GateDecision {
        status: if requires_approval {
            GateStatus::Ask
        } else {
            GateStatus::Pass
        },
        allowed_to_ask: true,
        requires_approval,
        failed_layer: None,
        reason: None,
        rule_trace: policy_decision.trace.clone(),
        policy: policy_decision,
        sandbox: sandbox_decision,
    }
}

impl GateDecision {
    fn deny(layer: BoundaryLayer, reason: String, policy: PolicyDecision) -> Self {
        Self {
            status: GateStatus::Deny,
            allowed_to_ask: false,
            requires_approval: false,
            failed_layer: Some(layer),
            reason: Some(reason),
            rule_trace: policy.trace.clone(),
            policy,
            sandbox: SandboxDecision::allow(),
        }
    }
    pub fn with_sandbox_reason(mut self, reason: String) -> Self {
        self.reason = Some(reason);
        self
    }
}
