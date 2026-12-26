use crate::{open_native_plugin, LoadPolicy, PluginLockEntry, PluginLockFile};
use pangu_core::{Event, EventSink, PanguError, PluginKind};
use pangu_plugin::{PluginDescriptor, PluginHost, ToolExecutor};
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub struct DynamicPluginHost {
    policy: LoadPolicy,
    sink: Arc<dyn EventSink>,
    plugins: Vec<PluginDescriptor>,
    executors: Vec<Arc<dyn ToolExecutor>>,
    base_dir: PathBuf,
}

impl DynamicPluginHost {
    pub fn new(policy: LoadPolicy, sink: Arc<dyn EventSink>, lock_dir: impl Into<PathBuf>) -> Self {
        Self {
            policy,
            sink,
            plugins: Vec::new(),
            executors: Vec::new(),
            base_dir: lock_dir.into(),
        }
    }
    pub fn load_lock_file(&mut self, lock: &PluginLockFile) -> Vec<String> {
        lock.plugins
            .iter()
            .map(|e| {
                self.load_entry(e)
                    .map(|n| format!("loaded {n}"))
                    .unwrap_or_else(|e| e.to_string())
            })
            .collect()
    }
    pub fn load_entry(&mut self, entry: &PluginLockEntry) -> Result<usize, PanguError> {
        if !self.policy.allow_dynamic {
            return self.reject(entry, "disabled", "plugins.allow_dynamic is false");
        }
        let path = self.resolve_file(&entry.file);
        if entry.file.extension().and_then(|e| e.to_str()) == Some("rlib") {
            return self.reject(entry, "hash", ".rlib cannot be runtime-loaded");
        }
        match entry.kind {
            PluginKind::Native => {
                let bytes = std::fs::read(&path).map_err(|e| {
                    PanguError::PluginRejected(format!(
                        "cannot read plugin {}: {e}",
                        path.display()
                    ))
                })?;
                let (artifact, specs, lib, table) =
                    match open_native_plugin(&path, &bytes, entry, &self.policy) {
                        Ok(v) => v,
                        Err(err) => {
                            let stage = match err {
                                PanguError::HashMismatch(_) => "hash",
                                PanguError::AbiMismatch { .. } => "abi",
                                PanguError::InvalidSpec(_) => "spec",
                                _ => "signature_or_abi",
                            };
                            return self.reject(entry, stage, &err.to_string());
                        }
                    };
                let mut added = 0;
                for spec in &specs {
                    if let Ok(adapter) = crate::native::NativeToolAdapter::for_tool(
                        &spec.name,
                        Arc::clone(&lib),
                        table,
                        &specs,
                        Some(artifact.sha256.clone()),
                        artifact.signature_verified,
                    ) {
                        self.executors.push(adapter);
                        added += 1;
                    }
                }
                self.plugins.push(PluginDescriptor {
                    name: entry.name.clone(),
                    kind: PluginKind::Native,
                    sha256: Some(artifact.sha256.clone()),
                    signed: artifact.signature_verified,
                    abi_version: Some(artifact.abi_version),
                    os_isolated: false,
                });
                self.sink.emit(Event::PluginLoaded {
                    name: entry.name.clone(),
                    kind: PluginKind::Native,
                    sha256: Some(artifact.sha256),
                    signed: artifact.signature_verified,
                    abi_version: Some(artifact.abi_version),
                })?;
                Ok(added)
            }
            PluginKind::Wasm => {
                if !self.policy.wasm_enabled {
                    return self.reject(entry, "abi", "plugins.wasm_enabled is false");
                }
                self.load_wasm_entry(entry, &path)
            }
            PluginKind::Static => self.reject(
                entry,
                "spec",
                "static plugins are registered via ToolSet, not dynamic loader",
            ),
        }
    }

    #[cfg(not(feature = "wasm-runtime"))]
    fn load_wasm_entry(
        &mut self,
        entry: &PluginLockEntry,
        _path: &Path,
    ) -> Result<usize, PanguError> {
        self.reject(entry, "abi", "binary built without wasm-runtime feature")
    }

    #[cfg(feature = "wasm-runtime")]
    fn load_wasm_entry(
        &mut self,
        entry: &PluginLockEntry,
        path: &Path,
    ) -> Result<usize, PanguError> {
        let runtime = crate::WasmRuntime::new()?;
        let wasm = runtime.load_module(path)?;
        drop(wasm);
        self.reject(
            entry,
            "spec",
            "WASM component parsed, WIT guest adapter pending",
        )
    }

    fn resolve_file(&self, file: &Path) -> PathBuf {
        if file.is_absolute() {
            file.to_path_buf()
        } else {
            self.base_dir.join(file)
        }
    }
    fn reject<T>(
        &self,
        entry: &PluginLockEntry,
        stage: &str,
        reason: &str,
    ) -> Result<T, PanguError> {
        let _ = self.sink.emit(Event::PluginRejected {
            name: entry.name.clone(),
            kind: entry.kind,
            stage: stage.into(),
            reason: reason.into(),
        });
        Err(PanguError::PluginRejected(format!(
            "{} [{stage}]: {reason}",
            entry.name
        )))
    }
}

impl PluginHost for DynamicPluginHost {
    fn descriptors(&self) -> Vec<PluginDescriptor> {
        self.plugins.clone()
    }
    fn executors(&self) -> Vec<Arc<dyn ToolExecutor>> {
        self.executors.clone()
    }
}
