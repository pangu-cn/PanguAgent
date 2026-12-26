//! 模型回合编排与 `VerifiedAction` 唯一签发入口。
//!
//! - **承诺**：每次副作用按 `assess → L1/L2/L3 → L4 → VerifiedAction → ToolExecutor::execute` 执行；拒绝与失败以 `tool_result(is_error)` 回灌模型。
//! - **不承诺**：不自行制定操作者 Policy、不绕过冻结 contract；`explain` 不在此执行；对话恢复不携带审批。
//! - **不变量**：只有本 crate 调用 `VerifiedAction::issue`；插件 panic/错误降级为工具错误，不拖垮 run；无成功证据不能 `complete`。
mod context;
mod conversation;
mod deliverable;
mod gate;
mod provider;
mod run;

pub use context::{assemble_context, ContextWindow};
pub use conversation::{restore_snapshot, save_snapshot, ConversationSnapshot, ConversationStore};
pub use deliverable::{check_deliverables, DeliverableCheck};
pub use provider::{
    lookup_preset, model_price, provider_registry, ChatRequest, ChatResponse, FallbackProvider,
    MockProvider, ModelPreset, OpenAiCompatibleProvider, Provider,
};
pub use run::{Agent, AgentPhase, RunOutcome, RunStatus};

pub use pangu_boundary::{
    evaluate_static_gates, ApprovalHandler, ApprovalMode, ApprovalOutcome, ApprovalRequest,
    GateDecision, GateStatus, Policy, PolicyAction, PolicyDecision, RuleEvaluation, Sandbox,
    SandboxDecision, StaticGateInput,
};
pub use pangu_goal::GoalContract;
pub use pangu_plugin::{ToolExecutionResult, ToolSet, VerifiedAction};
