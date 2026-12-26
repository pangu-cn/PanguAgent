//! L1–L4 边界链、操作者配置模型、Policy、Sandbox 与 Approval。
//!
//! - **承诺**：L2 deny 优先且默认拒绝；L3 canonical path / symlink / glob / roots / argv / host 检查；L4 `NoAnswer` 永不同意。
//! - **不承诺**：不执行工具、不加载插件、不创建 `VerifiedAction`；explain/preview 输出不是授权。
//! - **不变量**：`Profile` 是审计声明，`Runtime` 是强制；非 local 探测失败绝不回退宿主机。
mod approval;
mod config;
mod gate;
mod policy;
mod runtime;
mod sandbox;

pub use approval::{
    redact_text, request_approval, ApprovalHandler, ApprovalOutcome, ApprovalRequest,
    StaticApproval, UnattendedApproval,
};
pub use config::{
    default_config_toml, embedded_config_toml, goal_draft_from_config, load_config,
    parse_config_str, BoundarySectionConfig, BrowserConfig, CheckpointSectionConfig, ConfigSource,
    ConversationConfig, EvalConfig, ExecutionConfig, ExecutionProfile, ExecutionRuntime,
    FallbackModelConfig, GoalSectionConfig, MemoryConfig, ModelConfig, PanguConfig, PluginsConfig,
    SkillsConfig, VerifyConfig, WorkspaceConfig,
};
pub use gate::{evaluate_static_gates, GateDecision, GateStatus, StaticGateInput};
pub use policy::{
    Policy, PolicyAction, PolicyDecision, PolicyRule, RuleEvaluation, RuleTraceStatus,
};
pub use runtime::{probe_runtime, RuntimeProbe};
pub use sandbox::{Sandbox, SandboxDecision, DEFAULT_READONLY_PROGRAMS};

pub use pangu_core::ApprovalMode;
pub use pangu_goal::GoalContract;
