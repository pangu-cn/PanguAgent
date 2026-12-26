//! 动态插件加载与适配：hash → 签名（可选）→ ABI → spec → 风险声明，严格顺序不可变。
//!
//! - **承诺**：`allow_dynamic = false` 时拒绝一切动态加载；`.rlib` 扩展名直接拒绝；原生适配器仅从 `VerifiedAction` 导出 envelope。
//! - **不承诺**：不在本 crate 做 Policy 决策；原生 cdylib 在进程内运行、无 OS 隔离；WASM 绑定由 `wasm-runtime` feature 控制。
//! - **不变量**：未通过前序校验绝不打开动态库或调用任何插件函数；策略授权仍由 L2–L4 完成。
mod host;
mod lockfile;
mod native;
mod validate;
mod wasm;

pub use host::DynamicPluginHost;
pub use lockfile::{create_lock_entry, PluginLockEntry, PluginLockFile, PLUGIN_LOCK_SCHEMA};
pub use native::{open_native_plugin, NativeLibrary, NativeToolAdapter};
pub use pangu_plugin_abi::PLUGIN_ABI_VERSION;
pub use validate::{
    validate_artifact_bytes, validate_exported_specs, LoadPolicy, ValidatedArtifact,
};
pub use wasm::{WasmExecutor, WasmRuntime};
