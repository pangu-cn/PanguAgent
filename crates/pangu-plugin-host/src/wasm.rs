use pangu_core::PanguError;

#[derive(Clone, Debug)]
pub struct WasmRuntime {
    enabled: bool,
}
impl WasmRuntime {
    pub fn new() -> Result<Self, PanguError> {
        Ok(Self {
            enabled: cfg!(feature = "wasm-runtime"),
        })
    }
    pub fn is_enabled(&self) -> bool {
        self.enabled
    }
    #[cfg(feature = "wasm-runtime")]
    pub fn load_module(&self, path: &std::path::Path) -> Result<WasmModuleHandle, PanguError> {
        let engine = wasmtime::Engine::default();
        let component = wasmtime::component::Component::from_file(&engine, path)
            .map_err(|e| PanguError::PluginRejected(format!("invalid WASM component: {e}")))?;
        Ok(WasmModuleHandle { engine, component })
    }
    #[cfg(not(feature = "wasm-runtime"))]
    pub fn load_module(&self, _path: &std::path::Path) -> Result<WasmModuleHandle, PanguError> {
        Err(PanguError::Unavailable(
            "wasm-runtime cargo feature disabled".into(),
        ))
    }
}

#[cfg(feature = "wasm-runtime")]
#[derive(Clone)]
pub struct WasmModuleHandle {
    pub engine: wasmtime::Engine,
    pub component: wasmtime::component::Component,
}
#[cfg(not(feature = "wasm-runtime"))]
#[derive(Clone, Debug)]
pub struct WasmModuleHandle;

pub struct WasmExecutor {
    pub plugin_name: String,
}
impl WasmExecutor {
    pub fn new(plugin_name: String, _module: WasmModuleHandle) -> Self {
        Self { plugin_name }
    }
}

#[async_trait::async_trait]
impl pangu_plugin::ToolExecutor for WasmExecutor {
    fn specs(&self) -> Vec<pangu_core::ToolSpec> {
        Vec::new()
    }
    fn assess(
        &self,
        _call: &pangu_core::ToolCall,
    ) -> Result<pangu_core::ResourceRequest, PanguError> {
        Err(PanguError::Unavailable(
            "WIT guest bindings pending component export wiring".into(),
        ))
    }
    async fn execute(
        &self,
        _action: &pangu_plugin::VerifiedAction,
    ) -> pangu_core::ToolExecutionResult {
        pangu_core::ToolExecutionResult::error("WIT guest bindings not wired in scaffold")
    }
}
