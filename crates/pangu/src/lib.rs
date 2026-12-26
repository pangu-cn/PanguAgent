//! CLI 的可测试支撑逻辑：demo、只读 events 导出、doctor 报告与操作者审批适配。
//!
//! - **承诺**：`events --verify` 在全部记录校验成功后才生成输出；demo 使用真实 AgentLoop。
//! - **不承诺**：库函数不绕过 L1–L4；stdout 文本不是审计权威。
//! - **不变量**：派生输出恒带 `derived: true`、`authoritative: false`。
use async_trait::async_trait;
use pangu_agent::{Agent, MockProvider, Policy, RunOutcome, RunStatus};
use pangu_boundary::{
    probe_runtime, ApprovalHandler, ApprovalOutcome, ApprovalRequest, PanguConfig, PolicyAction,
    PolicyRule, Sandbox,
};
use pangu_core::{Message, PanguError, RunId, ToolCall, ToolCallId};
use pangu_plugin::ToolSet;
use std::io::BufRead;
use std::path::Path;
use std::sync::Arc;

/// `pangu events read` 在内存中构造完整输出后才返回：校验失败时 stdout 不会收到任何前缀。
pub fn build_events_output(path: impl AsRef<Path>, verify: bool) -> Result<String, PanguError> {
    let path = path.as_ref();
    if verify {
        let records = pangu_journal::read_and_verify(path)?;
        let head = records
            .last()
            .map(|r| r.sha256.as_str())
            .unwrap_or(pangu_journal::GENESIS_HASH);
        let mut lines = Vec::with_capacity(records.len());
        for r in &records {
            lines.push(
                serde_json::json!({
                    "schema": "pangu-stream/1",
                    "derived": true,
                    "authoritative": false,
                    "integrity": head,
                    "origin": { "seq": r.seq, "sha": r.sha256, "event_id": r.event_id },
                    "event": r.event,
                })
                .to_string(),
            );
        }
        return Ok(if lines.is_empty() {
            String::new()
        } else {
            format!("{}\n", lines.join("\n"))
        });
    }
    let text = std::fs::read_to_string(path)?;
    let mut parsed = Vec::new();
    for (idx, line) in text.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let value: serde_json::Value = serde_json::from_str(line)
            .map_err(|e| PanguError::Integrity(format!("invalid JSON on line {}: {e}", idx + 1)))?;
        if let Some(schema) = value.get("schema").and_then(|v| v.as_str()) {
            if schema != "pangu-stream/1" {
                return Err(PanguError::Integrity(format!(
                    "unsupported event schema {schema} on line {}",
                    idx + 1
                )));
            }
            if value.get("derived").and_then(|v| v.as_bool()) != Some(true)
                || value.get("authoritative").and_then(|v| v.as_bool()) != Some(false)
            {
                return Err(PanguError::Integrity(format!(
                    "projection flags invalid on line {}",
                    idx + 1
                )));
            }
            parsed.push(value);
        } else if value.get("seq").is_some()
            && value.get("sha256").is_some()
            && value.get("event").is_some()
        {
            parsed.push(serde_json::json!({
                "schema": "pangu-stream/1", "derived": true, "authoritative": false, "integrity": null,
                "origin": { "seq": value["seq"], "sha": value["sha256"], "event_id": value.get("event_id") },
                "event": value["event"],
            }));
        } else {
            return Err(PanguError::Integrity(format!(
                "unrecognized event line {}",
                idx + 1
            )));
        }
    }
    Ok(if parsed.is_empty() {
        String::new()
    } else {
        format!(
            "{}\n",
            parsed
                .into_iter()
                .map(|v| v.to_string())
                .collect::<Vec<_>>()
                .join("\n")
        )
    })
}

pub async fn run_demo() -> Result<RunOutcome, PanguError> {
    let root = std::env::temp_dir().join(format!("pangu-demo-{}", RunId::new()));
    let workspace = root.join("ws");
    std::fs::create_dir_all(&workspace)?;
    std::fs::write(
        workspace.join("Cargo.toml"),
        b"[package]\nname = \"pangu-demo\"\nversion = \"0.1.0\"\n",
    )?;
    let journal_path = root.join("journal.jsonl");
    let run_id = RunId::new();
    let journal = Arc::new(pangu_journal::JournalSink::create(
        &journal_path,
        run_id.clone(),
    )?);

    let tools = Arc::new(ToolSet::new(pangu_tools::builtin_tools(&[], false))?);
    let mut draft = pangu_boundary::goal_draft_from_config(
        &PanguConfig::default(),
        workspace.clone(),
        "Read Cargo.toml and summarize it with evidence",
    );
    draft.frozen_plugins = tools.frozen_names().to_vec();
    draft.model = "deepseek-chat".into();
    let contract = draft.freeze()?;
    let sandbox = Sandbox::new(&contract)?;
    let policy = Policy::new(vec![PolicyRule {
        name: "demo-allow-read-file".into(),
        action: PolicyAction::Allow,
        tool_patterns: vec!["read_file".into()],
        ..Default::default()
    }]);
    let provider = Arc::new(MockProvider::new(vec![
        Message::assistant(
            vec![ToolCall {
                id: ToolCallId::new(),
                name: "read_file".into(),
                arguments: serde_json::json!({"path": "Cargo.toml"}),
            }],
            "reading Cargo.toml",
        ),
        Message::assistant(
            vec![ToolCall {
                id: ToolCallId::new(),
                name: "finish".into(),
                arguments: serde_json::json!({"status": "complete", "reason": "read Cargo.toml through L1-L4"}),
            }],
            "done",
        ),
    ]));
    let agent = Agent::new(
        contract,
        policy,
        sandbox,
        provider,
        tools,
        Arc::new(pangu_boundary::UnattendedApproval),
        journal.clone(),
    )?
    .with_run_id(run_id);
    let outcome = agent.run().await?;
    drop(agent);
    let records = pangu_journal::read_and_verify(&journal_path)?;
    let _ = journal.file_sha256()?;
    drop(journal);
    std::fs::remove_dir_all(&root).ok();
    if outcome.status != RunStatus::Complete {
        return Err(PanguError::Unavailable(format!(
            "demo did not complete: {} ({})",
            outcome.status_label(),
            outcome.reason
        )));
    }
    println!(
        "Pangu scripted demo: complete | journal_seq={} verified | evidence={} | cost_usd={:.6}",
        records.len(),
        outcome.evidence.len(),
        outcome.cost_usd
    );
    println!("derived=true authoritative=false (stdout summary; Journal was the verified audit authority)");
    Ok(outcome)
}

pub fn doctor_value(cfg: &PanguConfig, source: &pangu_boundary::ConfigSource) -> serde_json::Value {
    let probe = probe_runtime(cfg.execution.runtime, None)
        .map(|p| {
            format!(
                "available={} os_isolated={} {}",
                p.available, p.os_isolated, p.detail
            )
        })
        .unwrap_or_else(|e| e.to_string());
    serde_json::json!({
        "config_source": format!("{source:?}"),
        "workspace_root": cfg.workspace.root,
        "model": { "provider": cfg.model.provider, "model": cfg.model.model, "api_key_env": cfg.model.api_key_env, "plaintext_api_key_accepted": false },
        "execution": { "profile": cfg.execution.profile, "runtime": cfg.execution.runtime, "probe": probe, "firecracker": "always unavailable by design" },
        "boundary": { "allow_delegation": cfg.boundary.allow_delegation, "rules": cfg.boundary.rules.len(), "default_policy": "deny" },
        "plugins": cfg.plugins,
        "budget": cfg.budget,
        "defaults_off": ["dynamic_plugins", "skills", "memory", "browser", "checkpoint (experimental)", "conversation", "delegation"],
        "note": "local runtime has no OS isolation; workspace copy is file-level isolation only",
    })
}

pub fn validate_startup_config(cfg: &PanguConfig) -> Result<(), PanguError> {
    let preset =
        pangu_agent::lookup_preset(&cfg.model.provider, &cfg.model.model).ok_or_else(|| {
            PanguError::Config(format!(
                "unknown provider/model {}:{}",
                cfg.model.provider, cfg.model.model
            ))
        })?;
    if !preset.supports_tools {
        return Err(PanguError::Config(
            "configured model lacks tool calling".into(),
        ));
    }
    let context = cfg
        .model
        .context_window_tokens
        .unwrap_or(preset.context_window);
    if cfg.budget.max_input_tokens > context {
        return Err(PanguError::Config(format!(
            "budget.max_input_tokens {} exceeds model context window {context}",
            cfg.budget.max_input_tokens
        )));
    }
    if let Some(max_out) = cfg.model.max_output_tokens {
        if max_out > preset.max_output_tokens {
            return Err(PanguError::Config(
                "configured max_output_tokens exceeds model capability".into(),
            ));
        }
    }
    for p in &cfg.boundary.extra_readonly_commands {
        if p.is_empty() || p.contains('/') || p.contains('\\') || p == "." || p == ".." {
            return Err(PanguError::Config(format!(
                "extra_readonly_commands entries must be bare program names: {p}"
            )));
        }
    }
    let mut seen = std::collections::BTreeSet::new();
    seen.insert(format!("{}:{}", cfg.model.provider, cfg.model.model));
    for f in &cfg.model.fallback {
        let fp = pangu_agent::lookup_preset(&f.provider, &f.model).ok_or_else(|| {
            PanguError::Config(format!(
                "fallback provider/model {}:{} not in registry",
                f.provider, f.model
            ))
        })?;
        if !fp.supports_tools {
            return Err(PanguError::Config(
                "fallback model lacks tool calling".into(),
            ));
        }
        if f.input_usd_per_mtok.is_none() || f.output_usd_per_mtok.is_none() {
            return Err(PanguError::Config(
                "fallback candidate must have explicit resolvable pricing in scaffold".into(),
            ));
        }
        if !seen.insert(format!("{}:{}", f.provider, f.model)) {
            return Err(PanguError::Config("duplicate fallback candidate".into()));
        }
    }
    Ok(())
}

pub struct StdinApproval;
#[async_trait]
impl ApprovalHandler for StdinApproval {
    async fn approve(&self, request: &ApprovalRequest) -> ApprovalOutcome {
        eprintln!(
            "\n[L4 approval] tool={} risk={:?} ask={}",
            request.tool_name, request.risk, request.policy_ask
        );
        if let Some(diff) = &request.diff_preview {
            eprintln!("{diff}");
        }
        eprintln!(
            "Type `allow` to approve this action once; anything else, EOF or 120s timeout denies: "
        );
        let job = tokio::task::spawn_blocking(|| {
            let mut line = String::new();
            match std::io::stdin().lock().read_line(&mut line) {
                Ok(0) => None,
                Ok(_) => Some(line),
                Err(_) => None,
            }
        });
        match tokio::time::timeout(std::time::Duration::from_secs(120), job).await {
            Ok(Ok(Some(line))) if line.trim() == "allow" => ApprovalOutcome::Approved,
            Ok(Ok(Some(_))) => ApprovalOutcome::Denied,
            Ok(Ok(None)) => ApprovalOutcome::NoAnswer,
            Ok(Err(_)) => ApprovalOutcome::NoAnswer,
            Err(_) => ApprovalOutcome::TimedOut,
        }
    }
}

pub fn boundary_config() -> pangu_boundary::BoundarySectionConfig {
    pangu_boundary::BoundarySectionConfig::default()
}

pub fn default_readonly_hint() -> &'static str {
    "run_command has no general shell; extra_readonly_commands are operator assertions"
}
