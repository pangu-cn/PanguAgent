use crate::util::*;
use async_trait::async_trait;
use pangu_core::{
    EffectKind, PanguError, ResourceRequest, Reversibility, RiskLevel, ToolCall,
    ToolExecutionResult, ToolSpec,
};
use pangu_plugin::{ToolExecutor, VerifiedAction};
use serde_json::json;
use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;

#[derive(Default)]
pub struct HttpFetchTool;
#[async_trait]
impl ToolExecutor for HttpFetchTool {
    fn specs(&self) -> Vec<ToolSpec> {
        vec![closed_spec(
            "http_fetch",
            "Bounded HTTP GET to an allow-listed host without redirects or private IPs",
            RiskLevel::NeedsHuman,
            vec![EffectKind::ExternalRead],
            Reversibility::Reversible,
            schema_properties(json!({"url":{"type":"string"}}), &["url"]),
            vec!["net:get:allowlist"],
        )]
    }
    fn assess(&self, call: &ToolCall) -> Result<ResourceRequest, PanguError> {
        let url = req_string(&call.arguments, "url")?;
        let host = extract_host(url)?;
        Ok(ResourceRequest {
            hosts: vec![host],
            effects: vec![EffectKind::ExternalRead],
            ..Default::default()
        })
    }
    async fn execute(&self, action: &VerifiedAction) -> ToolExecutionResult {
        let url = match req_string(&action.call().arguments, "url") {
            Ok(v) => v,
            Err(e) => return ToolExecutionResult::error(e.to_string()),
        };
        let client = match reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(20))
            .build()
        {
            Ok(c) => c,
            Err(e) => return ToolExecutionResult::error(e.to_string()),
        };
        let response = match client.get(url).send().await {
            Ok(r) => r,
            Err(e) => return ToolExecutionResult::error(format!("HTTP GET failed: {e}")),
        };
        if response.status().is_redirection() {
            return ToolExecutionResult::error("HTTP redirect refused");
        }
        if response
            .content_length()
            .map(|n| n > 512 * 1024)
            .unwrap_or(false)
        {
            return ToolExecutionResult::error("HTTP body exceeds 512 KiB bound");
        }
        use futures::StreamExt;
        let mut bytes = Vec::new();
        let mut stream = response.bytes_stream();
        while let Some(chunk) = stream.next().await {
            let chunk = match chunk {
                Ok(c) => c,
                Err(e) => return ToolExecutionResult::error(e.to_string()),
            };
            if bytes.len() + chunk.len() > 512 * 1024 {
                return ToolExecutionResult::error("HTTP stream exceeded 512 KiB bound");
            }
            bytes.extend_from_slice(&chunk);
        }
        ToolExecutionResult::ok(
            String::from_utf8_lossy(&bytes),
            sha_evidence("http:get", format!("fetched {url}"), &bytes),
        )
    }
}

fn extract_host(url: &str) -> Result<String, PanguError> {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .ok_or_else(|| PanguError::Config("only http/https URLs are supported".into()))?;
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.is_empty() || authority.contains('@') {
        return Err(PanguError::Config(
            "URL authority missing or contains credentials".into(),
        ));
    }
    let host = if authority.starts_with('[') {
        authority
            .split(']')
            .next()
            .unwrap_or("")
            .trim_start_matches('[')
            .to_string()
    } else {
        authority.split(':').next().unwrap_or("").to_string()
    };
    if host.is_empty() {
        return Err(PanguError::Config("URL host is empty".into()));
    }
    Ok(host)
}

#[derive(Default)]
pub struct RunCommandTool;
#[async_trait]
impl ToolExecutor for RunCommandTool {
    fn specs(&self) -> Vec<ToolSpec> {
        vec![closed_spec(
            "run_command",
            "Run a non-shell allow-listed read-only command with bounded output",
            RiskLevel::NeedsHuman,
            vec![EffectKind::NoEffect],
            Reversibility::Reversible,
            schema_properties(
                json!({"program":{"type":"string"},"args":{"type":"array","items":{"type":"string"}}}),
                &["program"],
            ),
            vec!["process:readonly-allowlist"],
        )]
    }
    fn assess(&self, call: &ToolCall) -> Result<ResourceRequest, PanguError> {
        let program = req_string(&call.arguments, "program")?.to_string();
        let args = call
            .arguments
            .get("args")
            .and_then(|v| v.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        Ok(ResourceRequest {
            commands: vec![pangu_core::CommandRequest { program, args }],
            effects: vec![EffectKind::NoEffect],
            ..Default::default()
        })
    }
    async fn execute(&self, action: &VerifiedAction) -> ToolExecutionResult {
        let args = &action.call().arguments;
        let program = match req_string(args, "program") {
            Ok(v) => v,
            Err(e) => return ToolExecutionResult::error(e.to_string()),
        };
        if program.contains('/') || program.contains('\\') {
            return ToolExecutionResult::error("program must be a bare name");
        }
        let argv: Vec<String> = args
            .get("args")
            .and_then(|v| v.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        run_argv(action.workspace_root(), program, &argv).await
    }
}

pub(crate) async fn run_argv(
    root: &std::path::Path,
    program: &str,
    argv: &[String],
) -> ToolExecutionResult {
    let mut cmd = tokio::process::Command::new(program);
    cmd.args(argv)
        .current_dir(root)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    match tokio::time::timeout(Duration::from_secs(30), cmd.output()).await {
        Ok(Ok(out)) => {
            let mut combined = out.stdout;
            combined.extend_from_slice(&out.stderr);
            combined.truncate(128 * 1024);
            if out.status.success() {
                ToolExecutionResult::ok(
                    String::from_utf8_lossy(&combined),
                    sha_evidence(
                        &format!("run_command:exit0:{program}"),
                        format!("exit 0 from {program}"),
                        &combined,
                    ),
                )
            } else {
                ToolExecutionResult::error(format!(
                    "exit {:?}\n{}",
                    out.status.code(),
                    String::from_utf8_lossy(&combined)
                ))
            }
        }
        Ok(Err(e)) => ToolExecutionResult::error(format!("command spawn failed: {e}")),
        Err(_) => ToolExecutionResult::error("command timed out after 30s"),
    }
}

#[derive(Default)]
pub struct GitDiffTool;
#[async_trait]
impl ToolExecutor for GitDiffTool {
    fn specs(&self) -> Vec<ToolSpec> {
        vec![closed_spec(
            "git_diff",
            "Read-only git diff/status/log/show with whitelisted subcommands",
            RiskLevel::ReadOnly,
            vec![EffectKind::NoEffect],
            Reversibility::Reversible,
            schema_properties(
                json!({"subcommand":{"type":"string","enum":["diff","status","log","show"]},"path":{"type":"string"}}),
                &[],
            ),
            vec!["git:readonly"],
        )]
    }
    fn assess(&self, call: &ToolCall) -> Result<ResourceRequest, PanguError> {
        let sub = call
            .arguments
            .get("subcommand")
            .and_then(|v| v.as_str())
            .unwrap_or("diff");
        if !["diff", "status", "log", "show"].contains(&sub) {
            return Err(PanguError::Config("git subcommand not allowed".into()));
        }
        Ok(ResourceRequest {
            paths: vec![call
                .arguments
                .get("path")
                .and_then(|v| v.as_str())
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("."))],
            effects: vec![EffectKind::NoEffect],
            ..Default::default()
        })
    }
    async fn execute(&self, action: &VerifiedAction) -> ToolExecutionResult {
        let sub = action
            .call()
            .arguments
            .get("subcommand")
            .and_then(|v| v.as_str())
            .unwrap_or("diff");
        if !["diff", "status", "log", "show"].contains(&sub) {
            return ToolExecutionResult::error("git subcommand not allowed");
        }
        let mut argv = vec!["--no-pager".into(), sub.to_string()];
        if sub == "log" {
            argv.extend(["--oneline".into(), "-n".into(), "20".into()]);
        }
        if let Some(path) = action.call().arguments.get("path").and_then(|v| v.as_str()) {
            if path.starts_with('-') {
                return ToolExecutionResult::error("git path must not look like a flag");
            }
            argv.extend(["--".into(), path.to_string()]);
        }
        let mut cmd = tokio::process::Command::new("git");
        cmd.args(&argv)
            .current_dir(action.workspace_root())
            .env("GIT_OPTIONAL_LOCKS", "0")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        match tokio::time::timeout(Duration::from_secs(20), cmd.output()).await {
            Ok(Ok(out)) if out.status.success() => {
                let text: String = String::from_utf8_lossy(&out.stdout)
                    .chars()
                    .take(128 * 1024)
                    .collect();
                ToolExecutionResult::ok(
                    text.clone(),
                    sha_evidence("git:readonly", format!("git {sub}"), text.as_bytes()),
                )
            }
            Ok(Ok(out)) => {
                ToolExecutionResult::error(format!("git exited {:?}", out.status.code()))
            }
            Ok(Err(e)) => ToolExecutionResult::error(e.to_string()),
            Err(_) => ToolExecutionResult::error("git command timed out"),
        }
    }
}

pub struct VerifyTool {
    command: Vec<String>,
}
impl VerifyTool {
    pub fn new(command: Vec<String>) -> Self {
        Self { command }
    }
}
#[async_trait]
impl ToolExecutor for VerifyTool {
    fn specs(&self) -> Vec<ToolSpec> {
        if self.command.is_empty() {
            return Vec::new();
        }
        vec![closed_spec(
            "verify",
            "Run the operator-frozen verification command without model-supplied arguments",
            RiskLevel::NeedsHuman,
            vec![EffectKind::Workspace],
            Reversibility::Reversible,
            schema_properties(json!({}), &[]),
            vec!["verify:frozen-command"],
        )]
    }
    fn assess(&self, _call: &ToolCall) -> Result<ResourceRequest, PanguError> {
        let program = self
            .command
            .first()
            .cloned()
            .ok_or_else(|| PanguError::Config("verify command empty".into()))?;
        Ok(ResourceRequest {
            commands: vec![pangu_core::CommandRequest {
                program,
                args: self.command.iter().skip(1).cloned().collect(),
            }],
            effects: vec![EffectKind::Workspace],
            ..Default::default()
        })
    }
    async fn execute(&self, action: &VerifiedAction) -> ToolExecutionResult {
        let Some((program, rest)) = self.command.split_first() else {
            return ToolExecutionResult::error("verify command empty");
        };
        let result = run_argv(action.workspace_root(), program, rest).await;
        if result.success {
            let mut result = result;
            for e in &mut result.evidence {
                e.kind = format!("verify:{}", e.kind);
            }
            result
        } else {
            result
        }
    }
}
