use crate::util::*;
use pangu_core::{EffectKind, Reversibility, RiskLevel, ToolSpec};
use serde_json::json;

pub const BEGIN_ACT: &str = "begin_act";
pub const SUBMIT_PLAN: &str = "submit_plan";
pub const FINISH: &str = "finish";
pub const PROPOSE_MEMORY: &str = "propose_memory";
pub const DELEGATE_TASK: &str = "delegate_task";

pub fn control_specs(
    plan_first: bool,
    memory_enabled: bool,
    delegation_enabled: bool,
    depth: u8,
) -> Vec<ToolSpec> {
    let mut out = vec![
        closed_spec(
            SUBMIT_PLAN,
            "Submit a structured task list for audit; carries no execution permission",
            RiskLevel::ReadOnly,
            vec![EffectKind::NoEffect],
            Reversibility::Reversible,
            schema_properties(
                json!({"steps":{"type":"array","items":{"type":"string"}}}),
                &["steps"],
            ),
            vec!["control:plan"],
        ),
        closed_spec(
            FINISH,
            "Submit run status; complete requires successful tool evidence and deliverable checks",
            RiskLevel::ReadOnly,
            vec![EffectKind::NoEffect],
            Reversibility::Reversible,
            schema_properties(
                json!({"status":{"type":"string","enum":["complete","blocked","failed"]},"reason":{"type":"string"}}),
                &["status"],
            ),
            vec!["control:finish"],
        ),
    ];
    if plan_first {
        out.push(closed_spec(
            BEGIN_ACT,
            "End the read-only plan phase; does not grant any tool authorization",
            RiskLevel::ReadOnly,
            vec![EffectKind::NoEffect],
            Reversibility::Reversible,
            schema_properties(json!({}), &[]),
            vec!["control:phase"],
        ));
    }
    if memory_enabled {
        out.push(closed_spec(
            PROPOSE_MEMORY,
            "Propose a memory candidate for operator review; does not write accepted memory",
            RiskLevel::ReadOnly,
            vec![EffectKind::NoEffect],
            Reversibility::Reversible,
            schema_properties(json!({"content":{"type":"string"}}), &["content"]),
            vec!["memory:propose"],
        ));
    }
    if delegation_enabled && depth == 0 {
        out.push(closed_spec(
            DELEGATE_TASK,
            "Delegate a bounded child task with a narrowed contract at depth one",
            RiskLevel::NeedsHuman,
            vec![EffectKind::NoEffect],
            Reversibility::Reversible,
            schema_properties(json!({"objective":{"type":"string"}}), &["objective"]),
            vec!["collab:delegate-depth1"],
        ));
    }
    out
}
