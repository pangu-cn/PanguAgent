use crate::ToolExecutor;
use pangu_core::PluginKind;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginDescriptor {
    pub name: String,
    pub kind: PluginKind,
    pub sha256: Option<String>,
    pub signed: bool,
    pub abi_version: Option<u32>,
    pub os_isolated: bool,
}

/// 统一三种插件形态的只读目录；具体加载与校验由 `pangu-plugin-host` 负责。
pub trait PluginHost: Send + Sync {
    fn descriptors(&self) -> Vec<PluginDescriptor>;
    fn executors(&self) -> Vec<Arc<dyn ToolExecutor>>;
}
