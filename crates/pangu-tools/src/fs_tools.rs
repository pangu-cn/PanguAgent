use crate::util::*;
use async_trait::async_trait;
use pangu_core::{
    sha256_hex, EffectKind, PanguError, ResourceRequest, Reversibility, RiskLevel, ToolCall,
    ToolExecutionResult, ToolSpec,
};
use pangu_plugin::{ToolExecutor, VerifiedAction};
use serde_json::json;
use std::path::{Path, PathBuf};

const MAX_READ_BYTES: usize = 1024 * 1024;

#[derive(Default)]
pub struct ReadFileTool;
#[async_trait]
impl ToolExecutor for ReadFileTool {
    fn specs(&self) -> Vec<ToolSpec> {
        vec![closed_spec(
            "read_file",
            "Read a bounded UTF-8 file from the isolated workspace copy",
            RiskLevel::ReadOnly,
            vec![EffectKind::NoEffect],
            Reversibility::Reversible,
            schema_properties(
                json!({"path":{"type":"string"},"max_bytes":{"type":"integer","minimum":1,"maximum":1048576}}),
                &["path"],
            ),
            vec!["fs:read"],
        )]
    }
    fn assess(&self, call: &ToolCall) -> Result<ResourceRequest, PanguError> {
        Ok(ResourceRequest {
            paths: vec![PathBuf::from(req_string(&call.arguments, "path")?)],
            effects: vec![EffectKind::NoEffect],
            ..Default::default()
        })
    }
    async fn execute(&self, action: &VerifiedAction) -> ToolExecutionResult {
        let rel = match req_string(&action.call().arguments, "path") {
            Ok(v) => PathBuf::from(v),
            Err(e) => return ToolExecutionResult::error(e.to_string()),
        };
        let limit = action
            .call()
            .arguments
            .get("max_bytes")
            .and_then(|v| v.as_u64())
            .unwrap_or(MAX_READ_BYTES as u64)
            .min(MAX_READ_BYTES as u64) as usize;
        match resolve_existing(action.workspace_root(), &rel) {
            Ok(path) if path.is_file() => match std::fs::read(&path) {
                Ok(bytes) if bytes.len() <= limit => match std::str::from_utf8(&bytes) {
                    Ok(text) => ToolExecutionResult::ok(
                        text,
                        sha_evidence(
                            "file:read",
                            format!("read {} bytes from {}", bytes.len(), rel.display()),
                            &bytes,
                        ),
                    ),
                    Err(_) => ToolExecutionResult::error("file is not valid UTF-8"),
                },
                Ok(_) => ToolExecutionResult::error(format!("file exceeds max_bytes={limit}")),
                Err(e) => ToolExecutionResult::error(e.to_string()),
            },
            Ok(_) => ToolExecutionResult::error("path is not a regular file"),
            Err(e) => ToolExecutionResult::error(e.to_string()),
        }
    }
}

#[derive(Default)]
pub struct ListDirTool;
#[async_trait]
impl ToolExecutor for ListDirTool {
    fn specs(&self) -> Vec<ToolSpec> {
        vec![closed_spec(
            "list_dir",
            "List bounded directory entries inside the workspace copy",
            RiskLevel::ReadOnly,
            vec![EffectKind::NoEffect],
            Reversibility::Reversible,
            schema_properties(json!({"path":{"type":"string"}}), &["path"]),
            vec!["fs:list"],
        )]
    }
    fn assess(&self, call: &ToolCall) -> Result<ResourceRequest, PanguError> {
        Ok(ResourceRequest {
            paths: vec![PathBuf::from(req_string(&call.arguments, "path")?)],
            effects: vec![EffectKind::NoEffect],
            ..Default::default()
        })
    }
    async fn execute(&self, action: &VerifiedAction) -> ToolExecutionResult {
        let rel = match req_string(&action.call().arguments, "path") {
            Ok(v) => PathBuf::from(v),
            Err(e) => return ToolExecutionResult::error(e.to_string()),
        };
        let dir = match resolve_existing(action.workspace_root(), &rel) {
            Ok(p) if p.is_dir() => p,
            Ok(_) => return ToolExecutionResult::error("path is not a directory"),
            Err(e) => return ToolExecutionResult::error(e.to_string()),
        };
        let mut entries = Vec::new();
        match std::fs::read_dir(&dir) {
            Ok(it) => {
                for entry in it.take(501).flatten() {
                    let name = entry.file_name().to_string_lossy().into_owned();
                    if name == ".pangu" {
                        continue;
                    }
                    let suffix = if entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                        "/"
                    } else {
                        ""
                    };
                    entries.push(format!("{name}{suffix}"));
                }
            }
            Err(e) => return ToolExecutionResult::error(e.to_string()),
        }
        entries.sort();
        let content = entries.join("\n");
        let n = entries.len();
        ToolExecutionResult::ok(
            content.clone(),
            sha_evidence(
                "dir:list",
                format!("listed {n} entries"),
                content.as_bytes(),
            ),
        )
    }
}

#[derive(Default)]
pub struct SearchTool;
#[async_trait]
impl ToolExecutor for SearchTool {
    fn specs(&self) -> Vec<ToolSpec> {
        vec![closed_spec(
            "search",
            "Search bounded UTF-8 text matches with depth, result and output limits",
            RiskLevel::ReadOnly,
            vec![EffectKind::NoEffect],
            Reversibility::Reversible,
            schema_properties(
                json!({"pattern":{"type":"string"},"path":{"type":"string"}}),
                &["pattern"],
            ),
            vec!["fs:read"],
        )]
    }
    fn assess(&self, call: &ToolCall) -> Result<ResourceRequest, PanguError> {
        req_string(&call.arguments, "pattern")?;
        let base = call
            .arguments
            .get("path")
            .and_then(|v| v.as_str())
            .unwrap_or(".");
        Ok(ResourceRequest {
            paths: vec![PathBuf::from(base)],
            effects: vec![EffectKind::NoEffect],
            ..Default::default()
        })
    }
    async fn execute(&self, action: &VerifiedAction) -> ToolExecutionResult {
        let pattern = match req_string(&action.call().arguments, "pattern") {
            Ok(v) => v.to_string(),
            Err(e) => return ToolExecutionResult::error(e.to_string()),
        };
        let base = action
            .call()
            .arguments
            .get("path")
            .and_then(|v| v.as_str())
            .unwrap_or(".");
        let root = match resolve_existing(action.workspace_root(), Path::new(base)) {
            Ok(p) => p,
            Err(e) => return ToolExecutionResult::error(e.to_string()),
        };
        let mut matches = Vec::new();
        walk_search(&root, &root, &pattern, 0, &mut matches);
        let text = if matches.is_empty() {
            "no matches".to_string()
        } else {
            matches.join("\n")
        };
        ToolExecutionResult::ok(
            text.clone(),
            sha_evidence(
                "search:matches",
                format!("{} matches", matches.len()),
                text.as_bytes(),
            ),
        )
    }
}

fn walk_search(base: &Path, dir: &Path, needle: &str, depth: usize, out: &mut Vec<String>) {
    if depth > 8 || out.len() >= 200 {
        return;
    }
    let entries = match std::fs::read_dir(dir) {
        Ok(e) => e,
        Err(_) => return,
    };
    for entry in entries.flatten() {
        if out.len() >= 200 {
            break;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if matches!(name.as_str(), ".pangu" | ".git" | "target") {
            continue;
        }
        let path = entry.path();
        if entry.file_type().map(|t| t.is_symlink()).unwrap_or(true) {
            continue;
        }
        if path.is_dir() {
            walk_search(base, &path, needle, depth + 1, out);
        } else if path.is_file() {
            if let Ok(bytes) = std::fs::read(&path) {
                if bytes.len() > 1024 * 1024 {
                    continue;
                }
                if let Ok(text) = std::str::from_utf8(&bytes) {
                    for (idx, line) in text.lines().enumerate().take(5000) {
                        if line.contains(needle) {
                            let rel = path.strip_prefix(base).unwrap_or(&path).to_string_lossy();
                            let snippet: String = line.chars().take(240).collect();
                            out.push(format!("{rel}:{}:{snippet}", idx + 1));
                            if out.len() >= 200 {
                                break;
                            }
                        }
                    }
                }
            }
        }
    }
}

#[derive(Default)]
pub struct WriteFileTool;
#[async_trait]
impl ToolExecutor for WriteFileTool {
    fn specs(&self) -> Vec<ToolSpec> {
        vec![closed_spec(
            "write_file",
            "Create or replace a UTF-8 file inside the isolated workspace copy with diff audit",
            RiskLevel::Reversible,
            vec![EffectKind::Workspace],
            Reversibility::Reversible,
            schema_properties(
                json!({"path":{"type":"string"},"content":{"type":"string"}}),
                &["path", "content"],
            ),
            vec!["fs:write:workspace"],
        )]
    }
    fn assess(&self, call: &ToolCall) -> Result<ResourceRequest, PanguError> {
        req_string(&call.arguments, "content")?;
        Ok(ResourceRequest {
            paths: vec![PathBuf::from(req_string(&call.arguments, "path")?)],
            effects: vec![EffectKind::Workspace],
            ..Default::default()
        })
    }
    async fn execute(&self, action: &VerifiedAction) -> ToolExecutionResult {
        let args = &action.call().arguments;
        let rel = match req_string(args, "path") {
            Ok(v) => PathBuf::from(v),
            Err(e) => return ToolExecutionResult::error(e.to_string()),
        };
        let content = match req_string(args, "content") {
            Ok(v) => v,
            Err(e) => return ToolExecutionResult::error(e.to_string()),
        };
        if content.len() > MAX_READ_BYTES {
            return ToolExecutionResult::error("content exceeds 1 MiB bound");
        }
        let path = match resolve_for_write(action.workspace_root(), &rel) {
            Ok(p) => p,
            Err(e) => return ToolExecutionResult::error(e.to_string()),
        };
        match std::fs::write(&path, content.as_bytes()) {
            Ok(()) => {
                let summary = format!("wrote {} bytes to {}", content.len(), rel.display());
                let mut ev = sha_evidence("file:write", summary.clone(), content.as_bytes());
                ev[0].reference = Some(rel.to_string_lossy().into_owned());
                let _ = sha256_hex(content.as_bytes());
                ToolExecutionResult::ok(summary, ev)
            }
            Err(e) => ToolExecutionResult::error(e.to_string()),
        }
    }
}
