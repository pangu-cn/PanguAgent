use crate::PolicyRule;
use pangu_core::{ApprovalMode, BudgetLimits};
use pangu_goal::{DeliverableSpec, GoalDraft};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ExecutionProfile {
    #[default]
    Local,
    Container,
    Remote,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ExecutionRuntime {
    #[default]
    Local,
    Auto,
    Oci,
    Gvisor,
    Firecracker,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct WorkspaceConfig {
    pub root: PathBuf,
}
impl Default for WorkspaceConfig {
    fn default() -> Self {
        Self {
            root: PathBuf::from("."),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub struct FallbackModelConfig {
    pub provider: String,
    pub model: String,
    pub base_url: Option<String>,
    pub api_key_env: Option<String>,
    pub input_usd_per_mtok: Option<f64>,
    pub output_usd_per_mtok: Option<f64>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ModelConfig {
    pub provider: String,
    pub model: String,
    pub base_url: Option<String>,
    pub api_key_env: Option<String>,
    pub input_usd_per_mtok: Option<f64>,
    pub output_usd_per_mtok: Option<f64>,
    pub context_window_tokens: Option<u64>,
    pub max_output_tokens: Option<u64>,
    pub fallback: Vec<FallbackModelConfig>,
}
impl Default for ModelConfig {
    fn default() -> Self {
        Self {
            provider: "deepseek".into(),
            model: "deepseek-chat".into(),
            base_url: None,
            api_key_env: None,
            input_usd_per_mtok: None,
            output_usd_per_mtok: None,
            context_window_tokens: None,
            max_output_tokens: None,
            fallback: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ExecutionConfig {
    pub profile: ExecutionProfile,
    pub runtime: ExecutionRuntime,
    pub image: Option<String>,
    pub network: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct BoundarySectionConfig {
    pub allow_delegation: bool,
    pub extra_readonly_commands: Vec<String>,
    pub allowed_hosts: Vec<String>,
    pub rules: Vec<PolicyRule>,
}
#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct PluginsConfig {
    pub allow_dynamic: bool,
    pub verify_key: Option<String>,
    pub wasm_enabled: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct BudgetSectionConfig {
    pub max_turns: u64,
    pub max_input_tokens: u64,
    pub max_output_tokens: u64,
    pub max_cost_usd: f64,
    pub max_wall_clock_secs: u64,
}
impl Default for BudgetSectionConfig {
    fn default() -> Self {
        let b = BudgetLimits::default();
        Self {
            max_turns: b.max_turns,
            max_input_tokens: b.max_input_tokens,
            max_output_tokens: b.max_output_tokens,
            max_cost_usd: b.max_cost_usd,
            max_wall_clock_secs: b.max_wall_clock_secs,
        }
    }
}
impl From<&BudgetSectionConfig> for BudgetLimits {
    fn from(b: &BudgetSectionConfig) -> Self {
        Self {
            max_turns: b.max_turns,
            max_input_tokens: b.max_input_tokens,
            max_output_tokens: b.max_output_tokens,
            max_cost_usd: b.max_cost_usd,
            max_wall_clock_secs: b.max_wall_clock_secs,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct GoalSectionConfig {
    pub plan_first: bool,
    pub deliverables: Vec<DeliverableSpec>,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct VerifyConfig {
    pub command: Vec<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct MemoryConfig {
    pub enabled: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct SkillsConfig {
    pub enabled: bool,
    pub verify_key: Option<String>,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct BrowserConfig {
    pub enabled: bool,
    pub network: bool,
    pub executable: Option<PathBuf>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct CheckpointSectionConfig {
    pub enabled: bool,
    pub backend: String,
    pub artifact_root: PathBuf,
    pub exclude_roots: Vec<String>,
    pub max_snapshot_bytes: u64,
}
impl Default for CheckpointSectionConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            backend: "artifact".into(),
            artifact_root: PathBuf::from(".pangu/checkpoints"),
            exclude_roots: Vec::new(),
            max_snapshot_bytes: 256 * 1024 * 1024,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct ConversationConfig {
    pub enabled: bool,
    pub artifact_root: PathBuf,
    pub save_every_turn: bool,
}
impl Default for ConversationConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            artifact_root: PathBuf::from(".pangu/conversations"),
            save_every_turn: true,
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct EvalConfig {
    pub profile: Option<String>,
    pub issue_path: Option<PathBuf>,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct PanguConfig {
    pub workspace: WorkspaceConfig,
    pub model: ModelConfig,
    pub execution: ExecutionConfig,
    pub boundary: BoundarySectionConfig,
    pub plugins: PluginsConfig,
    pub budget: BudgetSectionConfig,
    pub goal: GoalSectionConfig,
    pub verify: VerifyConfig,
    pub memory: MemoryConfig,
    pub skills: SkillsConfig,
    pub browser: BrowserConfig,
    pub checkpoint: CheckpointSectionConfig,
    pub conversation: ConversationConfig,
    pub eval: EvalConfig,
}
pub fn embedded_config_toml() -> &'static str {
    include_str!("../../../config/boundary.toml")
}
pub fn parse_config_str(text: &str) -> Result<PanguConfig, pangu_core::PanguError> {
    toml::from_str(text)
        .map_err(|e| pangu_core::PanguError::Config(format!("invalid TOML config: {e}")))
}
pub fn default_config_toml() -> String {
    toml::to_string_pretty(&PanguConfig::default())
        .unwrap_or_else(|_| embedded_config_toml().to_string())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConfigSource {
    Explicit(PathBuf),
    Env(PathBuf),
    Cwd(PathBuf),
    User(PathBuf),
    Embedded,
}

pub fn load_config(
    explicit: Option<&Path>,
) -> Result<(PanguConfig, ConfigSource), pangu_core::PanguError> {
    if let Some(path) = explicit {
        return Ok((
            parse_config_str(&std::fs::read_to_string(path)?)?,
            ConfigSource::Explicit(path.to_path_buf()),
        ));
    }
    if let Ok(env_path) = std::env::var("PANGU_CONFIG") {
        let path = PathBuf::from(env_path);
        return Ok((
            parse_config_str(&std::fs::read_to_string(&path)?)?,
            ConfigSource::Env(path),
        ));
    }
    let cwd = PathBuf::from("pangu.toml");
    if cwd.is_file() {
        return Ok((
            parse_config_str(&std::fs::read_to_string(&cwd)?)?,
            ConfigSource::Cwd(cwd),
        ));
    }
    if let Some(home) = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")) {
        let user = PathBuf::from(home).join(".config/pangu/boundary.toml");
        if user.is_file() {
            return Ok((
                parse_config_str(&std::fs::read_to_string(&user)?)?,
                ConfigSource::User(user),
            ));
        }
    }
    Ok((
        parse_config_str(embedded_config_toml())?,
        ConfigSource::Embedded,
    ))
}

pub fn goal_draft_from_config(
    cfg: &PanguConfig,
    workspace_root: PathBuf,
    objective: impl Into<String>,
) -> GoalDraft {
    let mut draft = GoalDraft::new(objective, workspace_root);
    draft.model = cfg.model.model.clone();
    draft.budget = BudgetLimits::from(&cfg.budget);
    draft.plan_first = cfg.goal.plan_first;
    draft.deliverables = cfg.goal.deliverables.clone();
    draft.verify_command = cfg.verify.command.clone();
    draft.allow_delegation = cfg.boundary.allow_delegation;
    draft.readonly_commands = cfg.boundary.extra_readonly_commands.clone();
    draft.allowed_hosts = cfg.boundary.allowed_hosts.clone();
    draft.approval_mode = ApprovalMode::DestructiveAndAbove;
    draft.provider_fallbacks = cfg
        .model
        .fallback
        .iter()
        .map(|f| format!("{}:{}", f.provider, f.model))
        .collect();
    draft
}
