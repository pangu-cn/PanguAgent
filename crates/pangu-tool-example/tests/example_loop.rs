use pangu_agent::{Agent, MockProvider, RunStatus};
use pangu_boundary::{ApprovalOutcome, Policy, PolicyAction, PolicyRule, Sandbox, StaticApproval};
use pangu_core::{MemoryEventSink, Message, RunId, ToolCall, ToolCallId};
use pangu_plugin::ToolSet;
use pangu_tool_example::ExampleEchoPlugin;
use std::sync::Arc;

#[tokio::test]
async fn example_plugin_runs_only_via_agent_loop_and_c_exports_specs() {
    let dir = std::env::temp_dir().join(format!("pangu-example-{}", RunId::new()));
    std::fs::create_dir_all(&dir).unwrap();
    let table = pangu_tool_example::pangu_plugin_vtable();
    assert_eq!(table.abi_version, pangu_plugin_abi::PLUGIN_ABI_VERSION);
    let specs_buf = (table.specs)();
    let specs_raw = unsafe { specs_buf.copy_bytes() };
    (table.free)(specs_buf);
    let specs: Vec<pangu_core::ToolSpec> = serde_json::from_slice(&specs_raw).unwrap();
    assert_eq!(specs[0].name, "example_echo");

    let tools = Arc::new(ToolSet::new(vec![Arc::new(ExampleEchoPlugin)]).unwrap());
    let mut draft = pangu_goal::GoalDraft::new("transform text", &dir);
    draft.frozen_plugins = tools.frozen_names().to_vec();
    let contract = draft.freeze().unwrap();
    let policy = Policy::new(vec![PolicyRule {
        name: "allow-example".into(),
        action: PolicyAction::Allow,
        tool_patterns: vec!["example_echo".into()],
        ..Default::default()
    }]);
    let sandbox = Sandbox::new(&contract).unwrap();
    let provider = Arc::new(MockProvider::new(vec![
        Message::assistant(
            vec![ToolCall {
                id: ToolCallId::new(),
                name: "example_echo".into(),
                arguments: serde_json::json!({"text":"pangu"}),
            }],
            "echo",
        ),
        Message::assistant(
            vec![ToolCall {
                id: ToolCallId::new(),
                name: "finish".into(),
                arguments: serde_json::json!({"status":"complete"}),
            }],
            "done",
        ),
    ]));
    let agent = Agent::new(
        contract,
        policy,
        sandbox,
        provider,
        tools,
        Arc::new(StaticApproval::always(ApprovalOutcome::Approved)),
        Arc::new(MemoryEventSink::default()),
    )
    .unwrap();
    let outcome = agent.run().await.unwrap();
    assert_eq!(outcome.status, RunStatus::Complete);
    std::fs::remove_dir_all(dir).ok();
}
