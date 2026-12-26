use pangu_boundary::{ApprovalOutcome, Policy, PolicyAction, PolicyRule, Sandbox};
use pangu_core::{EffectKind, ResourceRequest, Reversibility, RiskLevel, ToolSpec};

fn spec(risk: RiskLevel, effects: Vec<EffectKind>) -> ToolSpec {
    ToolSpec {
        name: "read_file".into(),
        description: "read a bounded workspace file".into(),
        parameters: serde_json::json!({"type":"object","additionalProperties":false}),
        risk,
        effects,
        reversibility: Reversibility::Reversible,
        capabilities: vec!["fs:read".into()],
    }
}

#[test]
fn policy_is_deny_first_and_default_deny() {
    let s = spec(RiskLevel::ReadOnly, vec![EffectKind::NoEffect]);
    let allow = PolicyRule {
        name: "allow".into(),
        action: PolicyAction::Allow,
        tool_patterns: vec!["read_file".into()],
        paths: vec!["src/a.rs".into()],
        ..Default::default()
    };
    let deny = PolicyRule {
        name: "deny".into(),
        action: PolicyAction::Deny,
        tool_patterns: vec!["read_file".into()],
        ..Default::default()
    };
    let res = ResourceRequest {
        paths: vec!["src/a.rs".into()],
        ..Default::default()
    };
    let p = Policy::new(vec![allow.clone(), deny]);
    let d = p.evaluate(&s, &res, std::path::Path::new("/nonexistent"));
    assert_eq!(d.outcome, PolicyAction::Deny);

    // allow 规则的一个 path 未匹配就不能放行
    let res_two = ResourceRequest {
        paths: vec!["src/a.rs".into(), "src/b.rs".into()],
        ..Default::default()
    };
    assert_eq!(
        Policy::new(vec![allow])
            .evaluate(&s, &res_two, std::path::Path::new("/"))
            .outcome,
        PolicyAction::Deny
    );
    assert_eq!(
        Policy::default()
            .evaluate(&s, &res, std::path::Path::new("/"))
            .outcome,
        PolicyAction::Deny
    );
}

#[test]
fn sandbox_blocks_parent_escape_and_pangu_storage() {
    let dir = std::env::temp_dir().join(format!("pangu-sb-{}", pangu_core::RunId::new()));
    std::fs::create_dir_all(&dir).unwrap();
    let draft = pangu_boundary::goal_draft_from_config(
        &pangu_boundary::PanguConfig::default(),
        dir.clone(),
        "t",
    );
    let contract = draft.freeze().unwrap();
    let sb = Sandbox::new(&contract).unwrap();
    assert!(
        sb.check(&ResourceRequest {
            paths: vec!["Cargo.toml".into()],
            ..Default::default()
        })
        .allowed
    );
    assert!(
        !sb.check(&ResourceRequest {
            paths: vec!["../outside.txt".into()],
            ..Default::default()
        })
        .allowed
    );
    assert!(
        !sb.check(&ResourceRequest {
            paths: vec![".pangu/journal.jsonl".into()],
            ..Default::default()
        })
        .allowed
    );
    std::fs::remove_dir_all(dir).ok();
}

#[tokio::test]
async fn no_answer_and_timeout_fail_closed() {
    use pangu_boundary::{request_approval, ApprovalMode, ApprovalRequest, StaticApproval};
    let req = ApprovalRequest::new("write_file", RiskLevel::Reversible, "preview", false, None);
    assert_eq!(
        request_approval(
            &StaticApproval::always(ApprovalOutcome::NoAnswer),
            ApprovalMode::Always,
            &req
        )
        .await,
        ApprovalOutcome::NoAnswer
    );
    assert_eq!(
        request_approval(
            &pangu_boundary::UnattendedApproval,
            ApprovalMode::Always,
            &req
        )
        .await,
        ApprovalOutcome::NoAnswer
    );
    assert_eq!(
        request_approval(
            &StaticApproval::always(ApprovalOutcome::Approved),
            ApprovalMode::Never,
            &req
        )
        .await,
        ApprovalOutcome::NotRequired
    );
}
