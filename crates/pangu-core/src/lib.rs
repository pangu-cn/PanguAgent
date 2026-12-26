//! 共享词汇层：消息、工具调用、风险、资源声明、事件、预算上限和 ID。
//!
//! - **承诺**：纯数据类型与确定性工具函数，可被所有层无环引用。
//! - **不承诺**：不做策略判定、不执行工具、不决定预算停机。
//! - **不变量**：派生标记默认且只能由构造函数设为 `derived: true, authoritative: false`；模型侧数据不携带授权语义。
pub mod budget;
pub mod error;
pub mod event;
pub mod id;
pub mod message;
pub mod projection;
pub mod risk;
pub mod sink;
pub mod spec;
pub mod util;

pub use budget::BudgetLimits;
pub use error::PanguError;
pub use event::{BoundaryLayer, Event, PluginKind};
pub use id::{CheckpointId, EventId, RunId, ToolCallId};
pub use message::{Message, Role, TokenUsage, ToolCall};
pub use projection::ProjectionFlags;
pub use risk::{
    ApprovalMode, CommandRequest, EffectKind, ResourceRequest, Reversibility, RiskLevel,
};
pub use sink::{EventSink, MemoryEventSink, NullEventSink};
pub use spec::{Evidence, ToolExecutionResult, ToolSpec};
pub use util::{sha256_hex, unix_time_ms};
pub const SCHEMA_VERSION: &str = "pangu/1";
