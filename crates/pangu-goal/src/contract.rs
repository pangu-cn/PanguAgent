use pangu_core::{sha256_hex, ApprovalMode, BudgetLimits, PanguError};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DeliverableSpec {
    pub name: String,
    pub path: PathBuf,
    pub kind: String,
    pub acceptor: String,
}

#[derive(Clone, Debug)]
pub struct GoalDraft {
    pub objective: String,
    pub model: String,
    pub workspace_root: PathBuf,
    pub roots: Vec<PathBuf>,
    pub budget: BudgetLimits,
    pub approval_mode: ApprovalMode,
    pub forbidden_globs: Vec<String>,
    pub allowed_hosts: Vec<String>,
    pub readonly_commands: Vec<String>,
    pub verify_command: Vec<String>,
    pub frozen_plugins: Vec<String>,
    pub skill_index: Vec<String>,
    pub deliverables: Vec<DeliverableSpec>,
    pub plan_first: bool,
    pub allow_delegation: bool,
    pub provider_fallbacks: Vec<String>,
    pub environment: Vec<String>,
}

impl GoalDraft {
    pub fn new(objective: impl Into<String>, workspace_root: impl Into<PathBuf>) -> Self {
        Self {
            objective: objective.into(),
            model: "deepseek-chat".into(),
            workspace_root: workspace_root.into(),
            roots: Vec::new(),
            budget: BudgetLimits::default(),
            approval_mode: ApprovalMode::DestructiveAndAbove,
            forbidden_globs: vec!["**/.pangu/**".into()],
            allowed_hosts: Vec::new(),
            readonly_commands: Vec::new(),
            verify_command: Vec::new(),
            frozen_plugins: Vec::new(),
            skill_index: Vec::new(),
            deliverables: Vec::new(),
            plan_first: false,
            allow_delegation: false,
            provider_fallbacks: Vec::new(),
            environment: Vec::new(),
        }
    }

    pub fn freeze(mut self) -> Result<GoalContract, PanguError> {
        if self.objective.trim().is_empty() {
            return Err(PanguError::Config("objective must not be empty".into()));
        }
        self.workspace_root = canonical_dir(&self.workspace_root)?;
        if self.roots.is_empty() {
            self.roots.push(self.workspace_root.clone());
        }
        for root in &mut self.roots {
            *root = canonical_dir(root)?;
        }
        let mut contract = GoalContract {
            objective: self.objective,
            model: self.model,
            workspace_root: self.workspace_root,
            roots: self.roots,
            budget: self.budget,
            approval_mode: self.approval_mode,
            forbidden_globs: self.forbidden_globs,
            allowed_hosts: self.allowed_hosts,
            readonly_commands: self.readonly_commands,
            verify_command: self.verify_command,
            frozen_plugins: self.frozen_plugins,
            skill_index: self.skill_index,
            deliverables: self.deliverables,
            plan_first: self.plan_first,
            allow_delegation: self.allow_delegation,
            provider_fallbacks: self.provider_fallbacks,
            environment: self.environment,
            digest: String::new(),
        };
        contract.digest = digest_of(&contract)?;
        Ok(contract)
    }
}

/// 字段私有且没有 setter；模型只能通过新的 run 提议目标，不能修改已冻结实例。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GoalContract {
    objective: String,
    model: String,
    workspace_root: PathBuf,
    roots: Vec<PathBuf>,
    budget: BudgetLimits,
    approval_mode: ApprovalMode,
    forbidden_globs: Vec<String>,
    allowed_hosts: Vec<String>,
    readonly_commands: Vec<String>,
    verify_command: Vec<String>,
    frozen_plugins: Vec<String>,
    skill_index: Vec<String>,
    deliverables: Vec<DeliverableSpec>,
    plan_first: bool,
    allow_delegation: bool,
    provider_fallbacks: Vec<String>,
    environment: Vec<String>,
    digest: String,
}

impl GoalContract {
    pub fn digest(&self) -> &str {
        &self.digest
    }
    pub fn objective(&self) -> &str {
        &self.objective
    }
    pub fn model(&self) -> &str {
        &self.model
    }
    pub fn workspace_root(&self) -> &Path {
        &self.workspace_root
    }
    pub fn roots(&self) -> &[PathBuf] {
        &self.roots
    }
    pub fn budget(&self) -> &BudgetLimits {
        &self.budget
    }
    pub fn approval_mode(&self) -> ApprovalMode {
        self.approval_mode
    }
    pub fn forbidden_globs(&self) -> &[String] {
        &self.forbidden_globs
    }
    pub fn allowed_hosts(&self) -> &[String] {
        &self.allowed_hosts
    }
    pub fn readonly_commands(&self) -> &[String] {
        &self.readonly_commands
    }
    pub fn verify_command(&self) -> &[String] {
        &self.verify_command
    }
    pub fn frozen_plugins(&self) -> &[String] {
        &self.frozen_plugins
    }
    pub fn skill_index(&self) -> &[String] {
        &self.skill_index
    }
    pub fn deliverables(&self) -> &[DeliverableSpec] {
        &self.deliverables
    }
    pub fn plan_first(&self) -> bool {
        self.plan_first
    }
    pub fn allow_delegation(&self) -> bool {
        self.allow_delegation
    }
    pub fn provider_fallbacks(&self) -> &[String] {
        &self.provider_fallbacks
    }
    pub fn environment(&self) -> &[String] {
        &self.environment
    }

    pub fn validate_integrity(&self) -> Result<(), PanguError> {
        if digest_of(self)? != self.digest {
            return Err(PanguError::Integrity("GoalContract digest mismatch".into()));
        }
        Ok(())
    }

    /// 派生子 contract：预算不得超过父上限，审批模式不得放宽，roots/环境/冻结集不扩宽。
    pub fn derive_child(
        &self,
        objective: impl Into<String>,
        budget: BudgetLimits,
        approval_mode: ApprovalMode,
    ) -> Result<Self, PanguError> {
        self.validate_integrity()?;
        if !budget.is_within(&self.budget) {
            return Err(PanguError::Config(
                "child budget widens parent contract".into(),
            ));
        }
        if approval_mode < self.approval_mode {
            return Err(PanguError::Config(
                "child approval mode weakens parent contract".into(),
            ));
        }
        let child = Self {
            objective: objective.into(),
            budget,
            approval_mode,
            allow_delegation: false,
            ..self.clone()
        };
        Self::freeze_from_contract(child)
    }

    fn freeze_from_contract(mut child: Self) -> Result<Self, PanguError> {
        child.digest = String::new();
        child.digest = digest_of(&child)?;
        Ok(child)
    }
}

fn digest_of(contract: &GoalContract) -> Result<String, PanguError> {
    let mut value = serde_json::to_value(contract)?;
    if let Some(obj) = value.as_object_mut() {
        obj.remove("digest");
    }
    Ok(sha256_hex(serde_json::to_vec(&value)?))
}

fn canonical_dir(path: &Path) -> Result<PathBuf, PanguError> {
    Ok(path.canonicalize()?)
}
