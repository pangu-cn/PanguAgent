use pangu_core::{sha256_hex, PanguError, PluginKind};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const PLUGIN_LOCK_SCHEMA: &str = "pangu-plugins-lock/1";

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PluginLockEntry {
    pub name: String,
    pub kind: PluginKind,
    pub file: PathBuf,
    pub sha256: String,
    pub abi_version: u32,
    #[serde(default)]
    pub signed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signature: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PluginLockFile {
    pub schema: String,
    #[serde(default)]
    pub plugins: Vec<PluginLockEntry>,
}

impl PluginLockFile {
    pub fn from_json(text: &str) -> Result<Self, PanguError> {
        let lock: Self = serde_json::from_str(text)?;
        if lock.schema != PLUGIN_LOCK_SCHEMA {
            return Err(PanguError::PluginRejected(format!(
                "unsupported plugin lock schema {}",
                lock.schema
            )));
        }
        Ok(lock)
    }
    pub fn load(path: impl AsRef<Path>) -> Result<Self, PanguError> {
        Self::from_json(&std::fs::read_to_string(path)?)
    }
    pub fn save(&self, path: impl AsRef<Path>) -> Result<(), PanguError> {
        if let Some(parent) = path.as_ref().parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, serde_json::to_string_pretty(self)?)?;
        Ok(())
    }
    pub fn find(&self, name: &str) -> Option<&PluginLockEntry> {
        self.plugins.iter().find(|p| p.name == name)
    }
    pub fn upsert(&mut self, entry: PluginLockEntry) {
        if let Some(slot) = self.plugins.iter_mut().find(|p| p.name == entry.name) {
            *slot = entry;
        } else {
            self.plugins.push(entry);
            self.plugins.sort_by(|a, b| a.name.cmp(&b.name));
        }
    }
}

pub fn create_lock_entry(
    file: impl AsRef<Path>,
    name: impl Into<String>,
    kind: PluginKind,
    abi_version: u32,
) -> Result<PluginLockEntry, PanguError> {
    let path = file.as_ref();
    if path.extension().and_then(|e| e.to_str()) == Some("rlib") {
        return Err(PanguError::PluginRejected(
            ".rlib is a static library and cannot be loaded".into(),
        ));
    }
    let bytes = std::fs::read(path)?;
    let file_name = path
        .file_name()
        .map(PathBuf::from)
        .unwrap_or_else(|| path.to_path_buf());
    Ok(PluginLockEntry {
        name: name.into(),
        kind,
        file: file_name,
        sha256: sha256_hex(&bytes),
        abi_version,
        signed: false,
        signature: None,
    })
}
