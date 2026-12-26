//! 插件模板：一个纯文本静态插件，同时导出原生 `cdylib` C vtable 与 C ABI 入口。
//!
//! - **承诺**：`crate-type = ["cdylib", "rlib"]`；`execute` 只接收 `VerifiedAction`；动态 `execute` 只读取 `VerifiedActionEnvelope`。
//! - **不承诺**：`.rlib` 不能运行时加载；本示例无文件/网络/命令副作用；原生 `cdylib` 无 OS 隔离。
//! - **不变量**：测试经 `MockProvider` + 真实 `Agent` 运行，绝不手动构造 `VerifiedAction`。
use async_trait::async_trait;
use pangu_agent::VerifiedAction;
use pangu_core::{
    sha256_hex, EffectKind, PanguError, ResourceRequest, Reversibility, RiskLevel, ToolCall,
    ToolExecutionResult, ToolSpec,
};
use pangu_plugin::ToolExecutor;
use pangu_plugin_abi::{CByteBuf, CByteSlice, CPluginVTable, PLUGIN_ABI_VERSION};
use serde_json::json;

#[derive(Default)]
pub struct ExampleEchoPlugin;

pub fn default_dynamic_load_policy() -> pangu_plugin_host::LoadPolicy {
    pangu_plugin_host::LoadPolicy::default()
}

fn example_spec() -> ToolSpec {
    ToolSpec {
        name: "example_echo".into(),
        description: "Deterministically uppercase bounded text to demonstrate the plugin protocol"
            .into(),
        parameters: json!({"type":"object","properties":{"text":{"type":"string"}},"required":["text"],"additionalProperties":false}),
        risk: RiskLevel::ReadOnly,
        effects: vec![EffectKind::NoEffect],
        reversibility: Reversibility::Reversible,
        capabilities: vec!["example:text-transform".into()],
    }
}

fn run_pure(arguments: &serde_json::Value) -> Result<ToolExecutionResult, PanguError> {
    let text = arguments
        .get("text")
        .and_then(|v| v.as_str())
        .ok_or_else(|| PanguError::Config("text argument required".into()))?;
    if text.len() > 64 * 1024 {
        return Err(PanguError::Config(
            "text exceeds 64 KiB example bound".into(),
        ));
    }
    let out = text.to_uppercase();
    Ok(ToolExecutionResult::ok(
        out.clone(),
        vec![pangu_core::Evidence {
            kind: "example:uppercase".into(),
            summary: format!("uppercased {} chars", text.chars().count()),
            reference: None,
            digest: Some(sha256_hex(out.as_bytes())),
        }],
    ))
}

#[async_trait]
impl ToolExecutor for ExampleEchoPlugin {
    fn specs(&self) -> Vec<ToolSpec> {
        vec![example_spec()]
    }
    fn assess(&self, call: &ToolCall) -> Result<ResourceRequest, PanguError> {
        if call.name != "example_echo" {
            return Err(PanguError::Config(format!("unexpected tool {}", call.name)));
        }
        run_pure(&call.arguments)?;
        Ok(ResourceRequest::default())
    }
    async fn execute(&self, action: &VerifiedAction) -> ToolExecutionResult {
        if action.call().name != "example_echo" {
            return ToolExecutionResult::error("wrong tool for ExampleEchoPlugin");
        }
        run_pure(&action.call().arguments)
            .unwrap_or_else(|e| ToolExecutionResult::error(e.to_string()))
    }
}

extern "C" fn ffi_specs() -> CByteBuf {
    CByteBuf::from_vec(serde_json::to_vec(&vec![example_spec()]).unwrap_or_else(|_| b"[]".to_vec()))
}

extern "C" fn ffi_assess(input: CByteSlice) -> CByteBuf {
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe {
        let bytes = input.as_slice();
        let call: ToolCall = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        ExampleEchoPlugin.assess(&call).map_err(|e| e.to_string())
    }));
    reply_bytes(match result {
        Ok(Ok(r)) => Ok(serde_json::to_value(r).unwrap_or(serde_json::Value::Null)),
        Ok(Err(e)) => Err(e),
        Err(_) => Err("assess panicked".into()),
    })
}

extern "C" fn ffi_execute(input: CByteSlice) -> CByteBuf {
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe {
        let envelope: pangu_plugin::VerifiedActionEnvelope =
            serde_json::from_slice(input.as_slice()).map_err(|e| e.to_string())?;
        if envelope.tool_name != "example_echo" {
            return Err("envelope tool_name mismatch".into());
        }
        let args: serde_json::Value =
            serde_json::from_str(&envelope.arguments_json).map_err(|e| e.to_string())?;
        run_pure(&args)
            .map_err(|e| e.to_string())
            .and_then(|r| serde_json::to_value(r).map_err(|e| e.to_string()))
    }));
    reply_bytes(match result {
        Ok(v) => v,
        Err(_) => Err("execute panicked".into()),
    })
}

extern "C" fn ffi_free(buf: CByteBuf) {
    unsafe { buf.free_box() };
}

fn reply_bytes(value: Result<serde_json::Value, String>) -> CByteBuf {
    let json = match value {
        Ok(data) => json!({"ok": true, "data": data, "error": null}),
        Err(error) => json!({"ok": false, "data": null, "error": error}),
    };
    CByteBuf::from_vec(serde_json::to_vec(&json).unwrap_or_else(|_| br#"{"ok":false}"#.to_vec()))
}

#[no_mangle]
pub extern "C" fn pangu_plugin_vtable() -> CPluginVTable {
    CPluginVTable {
        abi_version: PLUGIN_ABI_VERSION,
        specs: ffi_specs,
        assess: ffi_assess,
        execute: ffi_execute,
        free: ffi_free,
    }
}
