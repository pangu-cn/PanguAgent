use pangu_agent::{Agent, MockProvider, Policy, RunStatus};
use pangu_boundary::{PolicyAction, PolicyRule, Sandbox, StaticApproval};
use pangu_core::{ApprovalMode, Event, MemoryEventSink, Message, RunId, ToolCall, ToolCallId};
use pangu_plugin::{ToolExecutor, ToolSet};
use pangu_tools::{ReadFileTool, WriteFileTool};
use std::sync::Arc;

fn temp_workspace() -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("pangu-agent-test-{}", RunId::new()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("Cargo.toml"), "[package]\nname = \"demo\"\n").unwrap();
    dir
}

fn make_agent(
    tools_list: Vec<Arc<dyn ToolExecutor>>,
    policy: Policy,
    approval_mode: ApprovalMode,
    approval: Arc<dyn pangu_agent::ApprovalHandler>,
    script: Vec<Message>,
) -> (std::path::PathBuf, Arc<MemoryEventSink>, Agent) {
    let dir = temp_workspace();
    let tools = Arc::new(ToolSet::new(tools_list).unwrap());
    let mut draft = pangu_boundary::goal_draft_from_config(
        &pangu_boundary::PanguConfig::default(),
        dir.clone(),
        "test contract",
    );
    draft.frozen_plugins = tools.frozen_names().to_vec();
    draft.approval_mode = approval_mode;
    let contract = draft.freeze().unwrap();
    let sandbox = Sandbox::new(&contract).unwrap();
    let sink = Arc::new(MemoryEventSink::default());
    let provider = Arc::new(MockProvider::new(script));
    let agent = Agent::new(
        contract,
        policy,
        sandbox,
        provider,
        tools,
        approval,
        sink.clone(),
    )
    .unwrap();
    (dir, sink, agent)
}

fn finish_msg() -> Message {
    Message::assistant(
        vec![ToolCall {
            id: ToolCallId::new(),
            name: "finish".into(),
            arguments: serde_json::json!({"status":"complete"}),
        }],
        "finish",
    )
}

fn allow_tool(name: &str) -> PolicyRule {
    PolicyRule {
        name: format!("allow-{name}"),
        action: PolicyAction::Allow,
        tool_patterns: vec![name.into()],
        ..Default::default()
    }
}

#[tokio::test]
async fn read_file_then_finish_completes_with_evidence() {
    let (dir, sink, agent) = make_agent(
        vec![Arc::new(ReadFileTool)],
        Policy::new(vec![allow_tool("read_file")]),
        ApprovalMode::DestructiveAndAbove,
        Arc::new(StaticApproval::always(
            pangu_agent::ApprovalOutcome::Approved,
        )),
        vec![
            Message::assistant(
                vec![ToolCall {
                    id: ToolCallId::new(),
                    name: "read_file".into(),
                    arguments: serde_json::json!({"path":"Cargo.toml"}),
                }],
                "read",
            ),
            finish_msg(),
        ],
    );
    let outcome = agent.run().await.unwrap();
    assert_eq!(outcome.status, RunStatus::Complete, "{}", outcome.reason);
    assert!(!outcome.evidence.is_empty());
    assert!(sink.events().iter().any(|e| matches!(e, Event::ToolFinished { name, success, .. } if name == "read_file" && *success)));
    std::fs::remove_dir_all(dir).ok();
}

#[tokio::test]
async fn default_deny_and_no_answer_never_touch_files() {
    let (dir, sink, agent) = make_agent(
        vec![Arc::new(WriteFileTool)],
        Policy::default(), // default deny
        ApprovalMode::Always,
        Arc::new(StaticApproval::always(
            pangu_agent::ApprovalOutcome::Approved,
        )),
        vec![
            Message::assistant(
                vec![ToolCall {
                    id: ToolCallId::new(),
                    name: "write_file".into(),
                    arguments: serde_json::json!({"path":"forbidden.txt","content":"bad"}),
                }],
                "try",
            ),
            finish_msg(),
        ],
    );
    let outcome = agent.run().await.unwrap();
    assert_ne!(outcome.status, RunStatus::Complete);
    assert!(!dir.join("forbidden.txt").exists());
    assert!(sink.events().iter().any(|e| matches!(
        e,
        Event::ToolBlocked {
            layer: pangu_core::BoundaryLayer::L2,
            ..
        }
    )));
    std::fs::remove_dir_all(&dir).ok();

    let (dir2, sink2, agent2) = make_agent(
        vec![Arc::new(WriteFileTool)],
        Policy::new(vec![allow_tool("write_file")]),
        ApprovalMode::Always,
        Arc::new(StaticApproval::always(
            pangu_agent::ApprovalOutcome::NoAnswer,
        )),
        vec![
            Message::assistant(
                vec![ToolCall {
                    id: ToolCallId::new(),
                    name: "write_file".into(),
                    arguments: serde_json::json!({"path":"noanswer.txt","content":"bad"}),
                }],
                "try",
            ),
            finish_msg(),
        ],
    );
    agent2.run().await.unwrap();
    assert!(
        !dir2.join("noanswer.txt").exists(),
        "NoAnswer must fail closed"
    );
    assert!(sink2.events().iter().any(|e| matches!(
        e,
        Event::ToolBlocked {
            layer: pangu_core::BoundaryLayer::L4,
            ..
        }
    )));
    std::fs::remove_dir_all(dir2).ok();
}

#[tokio::test]
async fn finish_without_evidence_is_rejected_and_model_can_recover() {
    let (dir, _sink, agent) = make_agent(
        vec![Arc::new(ReadFileTool)],
        Policy::new(vec![allow_tool("read_file")]),
        ApprovalMode::Never,
        Arc::new(StaticApproval::always(
            pangu_agent::ApprovalOutcome::NoAnswer,
        )),
        vec![
            finish_msg(), // premature complete
            Message::assistant(
                vec![ToolCall {
                    id: ToolCallId::new(),
                    name: "read_file".into(),
                    arguments: serde_json::json!({"path":"Cargo.toml"}),
                }],
                "recover",
            ),
            finish_msg(),
        ],
    );
    let outcome = agent.run().await.unwrap();
    assert_eq!(outcome.status, RunStatus::Complete);
    std::fs::remove_dir_all(dir).ok();
}
