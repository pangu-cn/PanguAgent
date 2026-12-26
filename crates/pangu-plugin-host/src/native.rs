use crate::{LoadPolicy, ValidatedArtifact};
use async_trait::async_trait;
use libloading::{Library, Symbol};
use pangu_core::{PanguError, ResourceRequest, ToolCall, ToolExecutionResult, ToolSpec};
use pangu_plugin::ToolExecutor;
use pangu_plugin_abi::{
    CByteSlice, CPluginVTable, PluginEntryFn, C_ENTRY_SYMBOL, PLUGIN_ABI_VERSION,
};
use std::path::Path;
use std::sync::Arc;

pub struct NativeLibrary {
    // 必须晚于 vtable 使用生命周期：库句柄活到所有适配器析构之后。
    _library: Library,
    pub path: std::path::PathBuf,
}

pub fn open_native_plugin(
    path: &Path,
    bytes: &[u8],
    entry: &crate::PluginLockEntry,
    policy: &LoadPolicy,
) -> Result<
    (
        ValidatedArtifact,
        Vec<ToolSpec>,
        Arc<NativeLibrary>,
        CPluginVTable,
    ),
    PanguError,
> {
    if entry.kind != pangu_core::PluginKind::Native {
        return Err(PanguError::PluginRejected(
            "lock entry kind is not native".into(),
        ));
    }
    let artifact = crate::validate_artifact_bytes(entry, bytes, policy)?;
    let library = unsafe { Library::new(path) }.map_err(|e| {
        PanguError::PluginRejected(format!("failed to open cdylib {}: {e}", path.display()))
    })?;
    let (table, specs) = unsafe {
        let symbol: Symbol<PluginEntryFn> = library.get(C_ENTRY_SYMBOL).map_err(|e| {
            PanguError::PluginRejected(format!("missing pangu_plugin_vtable symbol: {e}"))
        })?;
        let table = symbol();
        if table.abi_version != PLUGIN_ABI_VERSION {
            return Err(PanguError::AbiMismatch {
                expected: PLUGIN_ABI_VERSION,
                found: table.abi_version,
            });
        }
        let buf = (table.specs)();
        let raw = buf.copy_bytes();
        (table.free)(buf);
        let specs: Vec<ToolSpec> = serde_json::from_slice(&raw)
            .map_err(|e| PanguError::InvalidSpec(format!("exported specs JSON invalid: {e}")))?;
        (table, specs)
    };
    crate::validate_exported_specs(&specs)?;
    let lib = Arc::new(NativeLibrary {
        _library: library,
        path: path.to_path_buf(),
    });
    Ok((artifact, specs, lib, table))
}

pub struct NativeToolAdapter {
    pub spec: ToolSpec,
    pub abi_version: u32,
    pub sha256: Option<String>,
    pub signed: bool,
    _library: Arc<NativeLibrary>,
    table: CPluginVTable,
}

impl NativeToolAdapter {
    pub fn for_tool(
        tool_name: &str,
        library: Arc<NativeLibrary>,
        table: CPluginVTable,
        specs: &[ToolSpec],
        sha256: Option<String>,
        signed: bool,
    ) -> Result<Arc<dyn ToolExecutor>, PanguError> {
        let spec = specs
            .iter()
            .find(|s| s.name == tool_name)
            .cloned()
            .ok_or_else(|| PanguError::InvalidSpec(format!("tool {tool_name} not exported")))?;
        Ok(Arc::new(Self {
            spec,
            abi_version: table.abi_version,
            sha256,
            signed,
            _library: library,
            table,
        }))
    }
    pub fn plugin_name(&self) -> &str {
        &self.spec.name
    }
}

#[async_trait]
impl ToolExecutor for NativeToolAdapter {
    fn specs(&self) -> Vec<ToolSpec> {
        vec![self.spec.clone()]
    }
    fn assess(&self, call: &ToolCall) -> Result<ResourceRequest, PanguError> {
        let input = serde_json::to_vec(call)?;
        let buf = (self.table.assess)(CByteSlice::from_slice(&input));
        let raw = unsafe { buf.copy_bytes() };
        (self.table.free)(buf);
        decode_reply(&raw)
    }
    async fn execute(&self, action: &pangu_plugin::VerifiedAction) -> ToolExecutionResult {
        let envelope = action.envelope();
        let input = match serde_json::to_vec(&envelope) {
            Ok(v) => v,
            Err(e) => return ToolExecutionResult::error(e.to_string()),
        };
        let buf = (self.table.execute)(CByteSlice::from_slice(&input));
        let raw = unsafe { buf.copy_bytes() };
        (self.table.free)(buf);
        decode_reply::<ToolExecutionResult>(&raw)
            .unwrap_or_else(|e| ToolExecutionResult::error(e.to_string()))
    }
}

fn decode_reply<T: serde::de::DeserializeOwned>(bytes: &[u8]) -> Result<T, PanguError> {
    let value: serde_json::Value = serde_json::from_slice(bytes)?;
    if value.get("ok").and_then(|v| v.as_bool()) != Some(true) {
        let err = value
            .get("error")
            .and_then(|v| v.as_str())
            .unwrap_or("plugin returned error reply")
            .to_string();
        return Err(PanguError::PluginRejected(err));
    }
    serde_json::from_value(
        value
            .get("data")
            .cloned()
            .unwrap_or(serde_json::Value::Null),
    )
    .map_err(Into::into)
}
