use clap::{Parser, Subcommand};
use pangu_agent::{
    Agent, ConversationStore, FallbackProvider, OpenAiCompatibleProvider, Provider, RunStatus,
};
use pangu_boundary::{
    goal_draft_from_config, load_config, probe_runtime, ExecutionRuntime, PanguConfig, Policy,
    Sandbox,
};
use pangu_core::{ApprovalMode, PanguError, PluginKind, RunId, ToolCall, ToolCallId};
use pangu_plugin::ToolSet;
use pangu_plugin_host::{create_lock_entry, validate_artifact_bytes, LoadPolicy, PluginLockFile};
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(Parser, Debug)]
#[command(
    name = "pangu",
    version,
    about = "Pangu Agent — bounded, auditable agent runtime"
)]
struct Cli {
    #[arg(long, global = true)]
    config: Option<PathBuf>,
    #[arg(long, global = true, alias = "enable-checkpoint")]
    checkpoint: bool,
    #[arg(long, global = true)]
    dangerously_unattended: bool,
    #[arg(long, global = true)]
    dry_run: bool,
    #[arg(long)]
    demo: bool,
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand, Debug)]
enum Command {
    Doctor,
    Config {
        #[arg(long)]
        file: PathBuf,
    },
    Run {
        prompt: String,
    },
    Events {
        #[command(subcommand)]
        action: EventsCommand,
    },
    Workspace {
        #[command(subcommand)]
        action: WorkspaceCommand,
    },
    Explain {
        tool: String,
        #[arg(long, default_value = "{}")]
        arguments: String,
    },
    Plugin {
        #[command(subcommand)]
        action: PluginCommand,
    },
    Models {
        #[command(subcommand)]
        action: ModelsCommand,
    },
    Memory {
        #[command(subcommand)]
        action: MemoryCommand,
    },
    Skills {
        #[command(subcommand)]
        action: SkillsCommand,
    },
    Session {
        #[command(subcommand)]
        action: SessionCommand,
    },
    Artifact {
        #[command(subcommand)]
        action: ArtifactCommand,
    },
    Rollback {
        #[arg(long)]
        checkpoint_id: String,
        #[arg(long)]
        source_node: String,
        #[arg(long)]
        rollback_id: String,
        #[arg(long)]
        reason: String,
    },
    Deliverable {
        #[command(subcommand)]
        action: DeliverableCommand,
    },
    Eval {
        #[command(subcommand)]
        action: EvalCommand,
    },
}

#[derive(Subcommand, Debug)]
enum EventsCommand {
    Read {
        path: PathBuf,
        #[arg(long)]
        verify: bool,
    },
}

#[derive(Subcommand, Debug)]
enum WorkspaceCommand {
    Diff {
        #[arg(long)]
        run: Option<String>,
    },
    Revert {
        #[arg(long)]
        to: u64,
        #[arg(long)]
        run: Option<String>,
    },
    Apply {
        #[arg(long, default_value_t = false)]
        yes: bool,
        #[arg(long)]
        run: Option<String>,
    },
}

#[derive(Subcommand, Debug)]
enum PluginCommand {
    Install {
        file: PathBuf,
        #[arg(long)]
        lock: Option<PathBuf>,
        #[arg(long)]
        name: Option<String>,
    },
    List {
        #[arg(long)]
        lock: Option<PathBuf>,
    },
    Verify {
        #[arg(long)]
        lock: Option<PathBuf>,
    },
}

#[derive(Subcommand, Debug)]
enum ModelsCommand {
    List,
}

#[derive(Subcommand, Debug)]
enum MemoryCommand {
    List,
    Accept {
        id: String,
        #[arg(long)]
        note: Option<String>,
    },
    Reject {
        id: String,
        #[arg(long)]
        note: Option<String>,
    },
    Revoke {
        id: String,
        #[arg(long)]
        note: Option<String>,
    },
}

#[derive(Subcommand, Debug)]
enum SkillsCommand {
    Keygen {
        #[arg(long)]
        out: PathBuf,
    },
    Install {
        source: PathBuf,
        #[arg(long)]
        name: Option<String>,
    },
    List,
    Verify {
        name: String,
    },
    Remove {
        name: String,
        #[arg(long, default_value_t = false)]
        yes: bool,
    },
}

#[derive(Subcommand, Debug)]
enum SessionCommand {
    Tree,
    Replay {
        #[arg(long)]
        node: String,
    },
}
#[derive(Subcommand, Debug)]
enum ArtifactCommand {
    Inspect {
        #[arg(long, default_value = ".pangu/checkpoints")]
        root: PathBuf,
    },
}
#[derive(Subcommand, Debug)]
enum DeliverableCommand {
    List,
    Accept {
        run: String,
    },
    Reject {
        run: String,
        #[arg(long)]
        reason: Option<String>,
    },
}
#[derive(Subcommand, Debug)]
enum EvalCommand {
    Run {
        #[arg(long)]
        issue: PathBuf,
        #[arg(long, default_value = "issue-fix")]
        profile: String,
    },
}

#[tokio::main]
async fn main() {
    if let Err(err) = run_cli().await {
        eprintln!("pangu: error: {err}");
        std::process::exit(1);
    }
}

async fn run_cli() -> Result<(), PanguError> {
    let cli = Cli::parse();
    if cli.demo {
        pangu_app::run_demo().await?;
        return Ok(());
    }
    let explicit_config = cli.config.clone();
    let global_checkpoint = cli.checkpoint;
    let unattended_flag = cli.dangerously_unattended;
    let dry_run_flag = cli.dry_run;
    let Some(command) = cli.command else {
        pangu_app::run_demo().await?;
        return Ok(());
    };

    match command {
        Command::Doctor => {
            let (cfg, source) = load_config(explicit_config.as_deref())?;
            println!(
                "{}",
                serde_json::to_string_pretty(&pangu_app::doctor_value(&cfg, &source))?
            );
            Ok(())
        }
        Command::Config { file } => {
            if file.exists() {
                return Err(PanguError::Config(format!(
                    "refusing to overwrite existing config {}",
                    file.display()
                )));
            }
            let text = toml::to_string_pretty(&PanguConfig::default())
                .map_err(|e| PanguError::Config(e.to_string()))?;
            std::fs::write(&file, text)?;
            println!("wrote {}", file.display());
            Ok(())
        }
        Command::Run { prompt } => {
            run_prompt(
                explicit_config.as_deref(),
                global_checkpoint,
                unattended_flag,
                dry_run_flag,
                &prompt,
            )
            .await
        }
        Command::Events {
            action: EventsCommand::Read { path, verify },
        } => {
            let output = pangu_app::build_events_output(path, verify)?;
            print!("{output}");
            Ok(())
        }
        Command::Explain { tool, arguments } => {
            let (cfg, _) = load_config(explicit_config.as_deref())?;
            let workspace = cfg.workspace.root.canonicalize()?;
            let draft = goal_draft_from_config(&cfg, workspace, "explain preview (not a run)");
            let contract = draft.freeze()?;
            let tools = ToolSet::new(pangu_tools::builtin_tools(
                &cfg.verify.command,
                cfg.browser.enabled,
            ))?;
            let spec = tools
                .get_spec(&tool)
                .ok_or_else(|| PanguError::InvalidSpec(format!("tool {tool} not registered")))?;
            let call = ToolCall {
                id: ToolCallId::new(),
                name: tool,
                arguments: serde_json::from_str(&arguments)
                    .map_err(|e| PanguError::Config(format!("--arguments must be JSON: {e}")))?,
            };
            let executor = tools
                .executor_for(&call.name)
                .ok_or_else(|| PanguError::InvalidSpec("missing executor".into()))?;
            let resources = executor.assess(&call)?;
            let policy = Policy::new(cfg.boundary.rules);
            let sandbox = Sandbox::new(&contract)?;
            let report = pangu_audit::explain_boundary(
                &contract,
                &policy,
                &sandbox,
                &spec,
                &resources,
                contract.plan_first(),
            )?;
            println!("{}", serde_json::to_string_pretty(&report)?);
            Ok(())
        }
        Command::Models {
            action: ModelsCommand::List,
        } => {
            println!(
                "{}",
                serde_json::to_string_pretty(&pangu_agent::provider_registry())?
            );
            Ok(())
        }
        Command::Plugin { action } => plugin_command(explicit_config.as_deref(), action),
        Command::Workspace { action } => {
            let (cfg, _) = load_config(explicit_config.as_deref())?;
            let source = cfg.workspace.root.canonicalize()?;
            workspace_command(&source, action)
        }
        Command::Memory { action } => {
            let (cfg, _) = load_config(explicit_config.as_deref())?;
            let file = pangu_memory::default_memory_file(&cfg.workspace.root);
            match action {
                MemoryCommand::List => {
                    let op = pangu_memory::MemoryOperator::open_path(&file)?;
                    println!("{}", serde_json::to_string_pretty(&op.list())?);
                }
                MemoryCommand::Accept { id, note } => {
                    let op = pangu_memory::MemoryOperator::open_path(&file)?;
                    println!("{}", serde_json::to_string_pretty(&op.accept(&id, note)?)?);
                }
                MemoryCommand::Reject { id, note } => {
                    let op = pangu_memory::MemoryOperator::open_path(&file)?;
                    println!("{}", serde_json::to_string_pretty(&op.reject(&id, note)?)?);
                }
                MemoryCommand::Revoke { id, note } => {
                    let op = pangu_memory::MemoryOperator::open_path(&file)?;
                    println!("{}", serde_json::to_string_pretty(&op.revoke(&id, note)?)?);
                }
            }
            Ok(())
        }
        Command::Skills { action } => skills_command(action),
        Command::Session { action } => {
            let (cfg, _) = load_config(explicit_config.as_deref())?;
            let ledger = cfg.workspace.root.join(".pangu/session-tree.json");
            let (report, replay_ok) = inspect_session_tree(&ledger)?;
            match action {
                SessionCommand::Tree => {
                    println!("{}", serde_json::to_string_pretty(&report)?);
                    Ok(())
                }
                SessionCommand::Replay { node } => {
                    if !replay_ok {
                        return Err(PanguError::Integrity("session ledger has missing-parent orphan or root anomaly; replay refused".into()));
                    }
                    let value: serde_json::Value =
                        serde_json::from_slice(&std::fs::read(&ledger)?)?;
                    let target = value
                        .get("nodes")
                        .and_then(|n| n.as_array())
                        .into_iter()
                        .flatten()
                        .find(|n| n.get("id").and_then(|i| i.as_str()) == Some(node.as_str()))
                        .ok_or_else(|| {
                            PanguError::Config(format!("unknown session node {node}"))
                        })?;
                    let messages = target.get("messages").ok_or_else(|| {
                        PanguError::Config("node has no recorded messages".into())
                    })?;
                    println!(
                        "{}",
                        serde_json::to_string_pretty(
                            &serde_json::json!({ "derived": true, "authoritative": false, "restores_workspace": false, "node": node, "messages": messages })
                        )?
                    );
                    Ok(())
                }
            }
        }
        Command::Artifact {
            action: ArtifactCommand::Inspect { root },
        } => {
            let report = pangu_workspace::inspect_artifact_root(root);
            let ok = report.status == "verified";
            println!("{}", serde_json::to_string_pretty(&report)?);
            if ok {
                Ok(())
            } else {
                Err(PanguError::Integrity(format!(
                    "artifact inspection status {}",
                    report.status
                )))
            }
        }
        Command::Rollback {
            checkpoint_id,
            source_node,
            rollback_id,
            reason,
        } => {
            let (cfg, _) = load_config(explicit_config.as_deref())?;
            if !(cfg.checkpoint.enabled || global_checkpoint) {
                return Err(PanguError::Config(
                    "checkpoint is disabled; pass --checkpoint and enable [checkpoint]".into(),
                ));
            }
            if unattended_flag {
                return Err(PanguError::Config(
                    "rollback is incompatible with --dangerously-unattended".into(),
                ));
            }
            let _ = (checkpoint_id, source_node, rollback_id, reason);
            Err(PanguError::Unavailable("artifact rollback CAS/transaction engine is not linked in this scaffold; zero files changed".into()))
        }
        Command::Deliverable { action } => {
            let (cfg, _) = load_config(explicit_config.as_deref())?;
            deliverable_command(&cfg.workspace.root.join(".pangu/deliverables"), action)
        }
        Command::Eval {
            action: EvalCommand::Run { issue, profile },
        } => {
            let (cfg, _) = load_config(explicit_config.as_deref())?;
            let workspace = cfg.workspace.root.canonicalize()?;
            let issue_bytes = std::fs::read(&issue)?;
            let git_rev = std::process::Command::new("git")
                .args(["rev-parse", "HEAD"])
                .current_dir(&workspace)
                .output()
                .ok()
                .filter(|o| o.status.success())
                .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
                .unwrap_or_else(|| "unavailable".into());
            let draft =
                goal_draft_from_config(&cfg, workspace.clone(), format!("eval profile {profile}"))
                    .freeze()?;
            let record = serde_json::json!({
                "schema": "pangu-eval-fact/1", "profile": profile,
                "issue_sha256": pangu_core::sha256_hex(&issue_bytes), "workspace_git": git_rev,
                "contract_digest": draft.digest(), "created_at_unix_ms": pangu_core::unix_time_ms(),
                "note": "machine-verifiable facts only; acceptance = verify evidence + operator sign-off"
            });
            let dir = workspace.join(".pangu/eval");
            std::fs::create_dir_all(&dir)?;
            let path = dir.join(format!("eval-{}.json", pangu_core::unix_time_ms()));
            std::fs::write(&path, serde_json::to_vec_pretty(&record)?)?;
            println!("{}", path.display());
            Ok(())
        }
    }
}

async fn run_prompt(
    config_arg: Option<&Path>,
    checkpoint_flag: bool,
    unattended_flag: bool,
    dry_run_flag: bool,
    prompt: &str,
) -> Result<(), PanguError> {
    let (mut cfg, source) = load_config(config_arg)?;
    pangu_app::validate_startup_config(&cfg)?;
    if cfg.execution.runtime != ExecutionRuntime::Local {
        let probe = probe_runtime(cfg.execution.runtime, None)?;
        if !probe.available || !probe.os_isolated {
            return Err(PanguError::Unavailable(format!(
                "declared runtime did not verify OS isolation: {}",
                probe.detail
            )));
        }
    }
    let src_root = cfg.workspace.root.canonicalize()?;
    let run_id = RunId::new();
    if dry_run_flag {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "dry_run": true, "config_source": format!("{source:?}"), "source_workspace": src_root,
                "copy_root": src_root.join(".pangu").join(format!("workspace-{run_id}")),
                "model": cfg.model.model, "budget": cfg.budget, "rules": cfg.boundary.rules, "verify": cfg.verify.command
            }))?
        );
        return Ok(());
    }
    let pangu_dir = src_root.join(".pangu");
    std::fs::create_dir_all(&pangu_dir)?;
    let workspace_copy = pangu_workspace::WorkspaceCopy::create(&src_root, &pangu_dir, &run_id)?;
    let tools = Arc::new(ToolSet::new(pangu_tools::builtin_tools(
        &cfg.verify.command,
        cfg.browser.enabled,
    ))?);
    let mut draft = goal_draft_from_config(&cfg, workspace_copy.copy_root.clone(), prompt);
    draft.roots = vec![workspace_copy.copy_root.clone()];
    draft.frozen_plugins = tools.frozen_names().to_vec();
    draft.model = cfg.model.model.clone();
    if checkpoint_flag {
        cfg.checkpoint.enabled = true;
    }
    if unattended_flag {
        draft.approval_mode = ApprovalMode::Never;
    }
    let contract = draft.freeze()?;
    let policy = Policy::new(cfg.boundary.rules.clone());
    let sandbox = Sandbox::new(&contract)?;
    let journal = Arc::new(pangu_journal::JournalSink::create(
        pangu_dir.join(format!("journal-{}.jsonl", pangu_core::unix_time_ms())),
        run_id.clone(),
    )?);
    let primary = OpenAiCompatibleProvider::from_model_config(&cfg.model)?;
    let provider: Arc<dyn Provider> = if cfg.model.fallback.is_empty() {
        primary
    } else {
        let mut fallbacks: Vec<Arc<dyn Provider>> = Vec::new();
        for f in &cfg.model.fallback {
            fallbacks.push(OpenAiCompatibleProvider::from_fallback(f)?);
        }
        FallbackProvider::new(primary, fallbacks, journal.clone())?
    };
    let approval: Arc<dyn pangu_agent::ApprovalHandler> = if unattended_flag {
        Arc::new(pangu_boundary::UnattendedApproval)
    } else {
        Arc::new(pangu_app::StdinApproval)
    };
    let mut agent = Agent::new(
        contract, policy, sandbox, provider, tools, approval, journal,
    )?
    .with_run_id(run_id)
    .with_unattended(unattended_flag);
    if cfg.memory.enabled {
        agent = agent.with_memory_queue(pangu_memory::MemoryQueue::open_persistent(
            pangu_memory::default_memory_file(&src_root),
        )?);
    }
    if cfg.conversation.enabled {
        agent = agent.with_conversation_store(ConversationStore::new(
            src_root.join(&cfg.conversation.artifact_root),
        ));
    }
    let outcome = agent.run().await?;
    let ok = outcome.status == RunStatus::Complete;
    println!(
        "{}",
        serde_json::to_string_pretty(
            &serde_json::json!({ "status": outcome.status_label(), "reason": outcome.reason, "evidence_count": outcome.evidence.len(), "turns": outcome.turns, "cost_usd": outcome.cost_usd, "workspace_copy": workspace_copy.copy_root, "apply": "pangu workspace apply --yes" })
        )?
    );
    if ok {
        Ok(())
    } else {
        Err(PanguError::Unavailable(format!(
            "run ended {}: {}",
            outcome.status_label(),
            outcome.reason
        )))
    }
}

fn plugin_command(config: Option<&Path>, action: PluginCommand) -> Result<(), PanguError> {
    let default_lock = PathBuf::from("plugins.lock");
    match action {
        PluginCommand::Install { file, lock, name } => {
            let lock_path = lock.unwrap_or(default_lock);
            let lock_dir = lock_path
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or(Path::new("."));
            std::fs::create_dir_all(lock_dir)?;
            let kind = match file.extension().and_then(|e| e.to_str()) {
                Some("wasm") => PluginKind::Wasm,
                Some("dll" | "so" | "dylib") => PluginKind::Native,
                Some("rlib") => {
                    return Err(PanguError::PluginRejected(
                        ".rlib cannot be installed as a runtime plugin".into(),
                    ))
                }
                _ => {
                    return Err(PanguError::PluginRejected(
                        "plugin artifact must be .dll/.so/.dylib/.wasm".into(),
                    ))
                }
            };
            let file_name = file
                .file_name()
                .ok_or_else(|| PanguError::Config("plugin path missing filename".into()))?
                .to_owned();
            let dest = lock_dir.join(&file_name);
            if file.canonicalize()? != dest.canonicalize().unwrap_or_default() {
                std::fs::copy(&file, &dest)?;
            }
            let plugin_name = name.unwrap_or_else(|| {
                file.file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "plugin".into())
            });
            let mut entry =
                create_lock_entry(&dest, plugin_name, kind, pangu_plugin_abi_version())?;
            entry.file = PathBuf::from(file_name);
            let mut lock_file = if lock_path.exists() {
                PluginLockFile::load(&lock_path)?
            } else {
                PluginLockFile {
                    schema: "pangu-plugins-lock/1".into(),
                    plugins: Vec::new(),
                }
            };
            lock_file.upsert(entry);
            lock_file.save(&lock_path)?;
            println!("installed lock entry into {} (runtime loading still requires plugins.allow_dynamic=true)", lock_path.display());
            Ok(())
        }
        PluginCommand::List { lock } => {
            let path = lock.unwrap_or(default_lock);
            let lock_file = if path.exists() {
                PluginLockFile::load(path)?
            } else {
                PluginLockFile {
                    schema: "pangu-plugins-lock/1".into(),
                    plugins: Vec::new(),
                }
            };
            println!("{}", serde_json::to_string_pretty(&lock_file)?);
            Ok(())
        }
        PluginCommand::Verify { lock } => {
            let path = lock.unwrap_or(default_lock);
            let lock_file = PluginLockFile::load(&path)?;
            let lock_dir = path
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or(Path::new("."));
            let cfg = load_config(config).map(|(c, _)| c).unwrap_or_default();
            let policy = LoadPolicy {
                allow_dynamic: true,
                wasm_enabled: true,
                verify_key_hex: cfg.plugins.verify_key,
            };
            for entry in &lock_file.plugins {
                let bytes = std::fs::read(lock_dir.join(&entry.file))?;
                let artifact = validate_artifact_bytes(entry, &bytes, &policy)?;
                println!(
                    "{} sha256={} signature_verified={} abi={} (spec check runs on dlopen)",
                    entry.name, artifact.sha256, artifact.signature_verified, artifact.abi_version
                );
            }
            Ok(())
        }
    }
}

fn pangu_plugin_abi_version() -> u32 {
    pangu_plugin_host::PLUGIN_ABI_VERSION
}

fn workspace_command(source: &Path, action: WorkspaceCommand) -> Result<(), PanguError> {
    let pangu_dir = source.join(".pangu");
    match action {
        WorkspaceCommand::Diff { run } => {
            let (journal_path, run_id) = select_journal(&pangu_dir, run.as_deref())?;
            let records = pangu_journal::read_and_verify(journal_path)?;
            let mut out = String::new();
            for r in records {
                if r.run_id == run_id {
                    if let pangu_core::Event::ToolDiff { unified_diff, .. } = r.event {
                        out.push_str(&unified_diff);
                    }
                }
            }
            print!("{out}");
            Ok(())
        }
        WorkspaceCommand::Revert { to, run } => {
            let (journal_path, run_id) = select_journal(&pangu_dir, run.as_deref())?;
            let copy_root = pangu_dir.join(format!("workspace-{run_id}"));
            if !copy_root.is_dir() {
                return Err(PanguError::Config(format!(
                    "workspace copy not found: {}",
                    copy_root.display()
                )));
            }
            let count = pangu_workspace::revert_from_diff_events(
                &journal_path,
                &copy_root,
                to,
                pangu_workspace::OperatorConfirmation::explicit_operator_action(),
            )?;
            println!(
                "reverted copy {} to journal seq {} ({} paths); original workspace untouched",
                copy_root.display(),
                to,
                count
            );
            Ok(())
        }
        WorkspaceCommand::Apply { yes, run } => {
            if !yes {
                return Err(PanguError::Config(
                    "workspace apply overwrites original files and requires explicit --yes".into(),
                ));
            }
            let copy = find_copy(&pangu_dir, run.as_deref())?;
            let n = pangu_workspace::apply_copy_to_source(
                source,
                &copy,
                pangu_workspace::OperatorConfirmation::explicit_operator_action(),
            )?;
            println!(
                "applied {n} files from {} to {}",
                copy.display(),
                source.display()
            );
            Ok(())
        }
    }
}

fn select_journal(
    pangu_dir: &Path,
    run_filter: Option<&str>,
) -> Result<(PathBuf, RunId), PanguError> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(pangu_dir)?
        .filter_map(|e| e.ok().map(|x| x.path()))
        .filter(|p| {
            p.file_name()
                .map(|n| n.to_string_lossy().starts_with("journal-"))
                .unwrap_or(false)
        })
        .collect();
    files.sort_by_key(|p| std::fs::metadata(p).and_then(|m| m.modified()).ok());
    for path in files.into_iter().rev() {
        let records = pangu_journal::read_and_verify(&path)?;
        let rid = records
            .first()
            .map(|r| r.run_id.clone())
            .unwrap_or_else(RunId::new);
        if run_filter.map(|f| rid.as_str() == f).unwrap_or(true) {
            return Ok((path, rid));
        }
    }
    Err(PanguError::Config(
        "no matching verified journal found".into(),
    ))
}

fn find_copy(pangu_dir: &Path, run: Option<&str>) -> Result<PathBuf, PanguError> {
    if let Some(r) = run {
        let p = pangu_dir.join(format!("workspace-{r}"));
        return if p.is_dir() {
            Ok(p)
        } else {
            Err(PanguError::Config(format!("missing copy {r}")))
        };
    }
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(pangu_dir)?
        .filter_map(|e| e.ok().map(|x| x.path()))
        .filter(|p| {
            p.is_dir()
                && p.file_name()
                    .map(|n| n.to_string_lossy().starts_with("workspace-"))
                    .unwrap_or(false)
        })
        .collect();
    dirs.sort_by_key(|p| std::fs::metadata(p).and_then(|m| m.modified()).ok());
    dirs.pop()
        .ok_or_else(|| PanguError::Config("no workspace copy found".into()))
}

fn skills_command(action: SkillsCommand) -> Result<(), PanguError> {
    let root = PathBuf::from(".pangu/skills");
    match action {
        SkillsCommand::Keygen { out } => Err(PanguError::Unavailable(format!("ed25519 key generation not wired in scaffold; write key externally to {} (no file written)", out.display()))),
        SkillsCommand::Install { source, name } => {
            let package = pangu_skill::install_package(&source, root.join(name.unwrap_or_else(|| source.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "skill".into()))))?;
            println!("installed verified skill {} requiring plugins {:?}", package.name, package.plugins);
            Ok(())
        }
        SkillsCommand::List => {
            let mut names = Vec::new();
            if root.is_dir() { for e in std::fs::read_dir(&root)? { let e = e?; if e.file_type()?.is_dir() { if let Ok(m) = pangu_skill::verify_package(e.path()) { names.push(m); } } } }
            println!("{}", serde_json::to_string_pretty(&serde_json::json!({ "skills": names, "operator-installed": true }))?);
            Ok(())
        }
        SkillsCommand::Verify { name } => {
            ensure_safe_name(&name)?;
            let manifest = pangu_skill::verify_package(root.join(&name))?;
            println!("{}", serde_json::to_string_pretty(&manifest)?);
            Ok(())
        }
        SkillsCommand::Remove { name, yes } => {
            ensure_safe_name(&name)?;
            if !yes { return Err(PanguError::Config("skills remove requires --yes".into())); }
            let target = root.join(name);
            if target.exists() { std::fs::remove_dir_all(target)?; }
            Ok(())
        }
    }
}

fn deliverable_command(dir: &Path, action: DeliverableCommand) -> Result<(), PanguError> {
    match action {
        DeliverableCommand::List => {
            let mut items = Vec::new();
            if dir.is_dir() {
                for e in std::fs::read_dir(dir)? {
                    let p = e?.path();
                    if p.extension().and_then(|s| s.to_str()) == Some("json")
                        && !p
                            .file_name()
                            .map(|n| n.to_string_lossy().starts_with("signoff-"))
                            .unwrap_or(false)
                    {
                        if let Ok(v) =
                            serde_json::from_slice::<serde_json::Value>(&std::fs::read(&p)?)
                        {
                            items.push(v);
                        }
                    }
                }
            }
            println!(
                "{}",
                serde_json::to_string_pretty(
                    &serde_json::json!({ "derived": true, "authoritative": false, "deliverables": items })
                )?
            );
            Ok(())
        }
        DeliverableCommand::Accept { run } => {
            ensure_safe_name(&run)?;
            write_signoff(dir, &run, "accepted", None)
        }
        DeliverableCommand::Reject { run, reason } => {
            ensure_safe_name(&run)?;
            write_signoff(dir, &run, "rejected", reason)
        }
    }
}

fn write_signoff(
    dir: &Path,
    run: &str,
    status: &str,
    reason: Option<String>,
) -> Result<(), PanguError> {
    if !dir.join(format!("{run}.json")).is_file() {
        return Err(PanguError::Config(
            "run deliverable snapshot not found".into(),
        ));
    }
    std::fs::write(
        dir.join(format!("signoff-{run}.json")),
        serde_json::to_vec_pretty(
            &serde_json::json!({ "run": run, "status": status, "reason": reason, "operator_signoff": true }),
        )?,
    )?;
    println!("{status} deliverable snapshot for run {run}");
    Ok(())
}

fn ensure_safe_name(name: &str) -> Result<(), PanguError> {
    if name.is_empty()
        || !name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err(PanguError::Config(format!("unsafe identifier {name}")));
    }
    Ok(())
}

fn inspect_session_tree(path: &Path) -> Result<(serde_json::Value, bool), PanguError> {
    let value: serde_json::Value = serde_json::from_slice(&std::fs::read(path)?)?;
    let nodes = value
        .get("nodes")
        .and_then(|n| n.as_array())
        .ok_or_else(|| PanguError::Integrity("session tree missing nodes array".into()))?;
    let mut ids = std::collections::BTreeMap::new();
    for n in nodes {
        let id = n
            .get("id")
            .and_then(|v| v.as_str())
            .ok_or_else(|| PanguError::Integrity("node missing id".into()))?;
        if ids.insert(id.to_string(), n).is_some() {
            return Err(PanguError::Integrity("duplicate session node id".into()));
        }
    }
    let mut orphan = 0usize;
    for n in nodes {
        if let Some(parent) = n.get("parent").and_then(|v| v.as_str()) {
            if !ids.contains_key(parent) {
                orphan += 1;
            }
        }
        let mut cur = n.get("parent").and_then(|v| v.as_str()).map(str::to_string);
        let mut steps = 0;
        while let Some(p) = cur {
            steps += 1;
            if steps > ids.len() {
                return Err(PanguError::Integrity("cycle in session tree".into()));
            }
            cur = ids
                .get(&p)
                .and_then(|node| node.get("parent"))
                .and_then(|v| v.as_str())
                .map(str::to_string);
        }
    }
    let replay_ok = orphan == 0;
    Ok((
        serde_json::json!({ "derived": true, "authoritative": false, "node_count": nodes.len(), "missing_parent_orphans": orphan, "warning": if orphan == 1 { "ordinary run root is not persisted; replay refuses" } else if orphan > 1 { "damaged session ledger" } else { "none" } }),
        replay_ok,
    ))
}
