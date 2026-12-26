//! 动态插件稳定边界：`abi_stable` 数据类型、手写 C vtable 与 Component Model WIT。
//!
//! - **承诺**：定义 ABI 版本、FFI 安全 JSON 编组类型和函数表；`.rlib` 永远不是加载目标。
//! - **不承诺**：不包含加载策略、签名验证或 Policy 决策。
//! - **不变量**：ABI 版本不匹配即拒绝；动态 `execute` 接收的是 `VerifiedActionEnvelope`，不是裸 `ToolCall`。
mod c_vtable;
mod stable;

pub use c_vtable::{CByteBuf, CByteSlice, CPluginVTable, PluginEntryFn, C_ENTRY_SYMBOL};
pub use pangu_core::RiskLevel;
pub use stable::{AbiPluginModule, AbiToolSpec};

pub const PLUGIN_ABI_VERSION: u32 = 1;
pub const WIT_PACKAGE: &str = "pangu:plugin@0.1.0";
