//! 插件抽象、ToolSet 注册表、构造期 spec 校验和动态加载宿主接口。
//!
//! - **承诺**：静态、原生 cdylib、WASM 三形态都以同一 `ToolSpec` 对模型透明，执行入口只接收 `&VerifiedAction`。
//! - **不承诺**：本 crate 不加载动态库、不做 L2 策略判定、不自行签发 `VerifiedAction`。
//! - **不变量**：`ToolExecutor::assess` 只做纯参数解析；`execute` 绝不接收裸 `ToolCall`；schema 必须 `additionalProperties: false`。
mod host;
mod spec_check;
mod tool_set;
mod verified;

pub use host::{PluginDescriptor, PluginHost};
pub use pangu_core::ToolCall;
pub use pangu_core::{Evidence, ToolExecutionResult};
pub use spec_check::validate_tool_spec;
pub use tool_set::{ExecutionEnvironment, ToolSet};
pub use verified::{VerifiedAction, VerifiedActionEnvelope};

use async_trait::async_trait;
use pangu_core::{ResourceRequest, ToolSpec};

/// 所有副作用插件的统一协议。
#[async_trait]
pub trait ToolExecutor: Send + Sync {
    fn specs(&self) -> Vec<ToolSpec>;
    fn assess(&self, call: &ToolCall) -> Result<ResourceRequest, pangu_core::PanguError>;
    async fn execute(&self, action: &VerifiedAction) -> ToolExecutionResult;
}
