use globset::{Glob, GlobMatcher};
use pangu_core::{CommandRequest, ResourceRequest};
use pangu_goal::GoalContract;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::net::IpAddr;
use std::path::{Path, PathBuf};

pub const DEFAULT_READONLY_PROGRAMS: [&str; 12] = [
    "pwd",
    "cat",
    "ls",
    "head",
    "tail",
    "grep",
    "wc",
    "sort",
    "uniq",
    "diff",
    "md5sum",
    "sha256sum",
];

#[derive(Clone)]
pub struct Sandbox {
    roots: Vec<PathBuf>,
    forbidden: Vec<GlobMatcher>,
    allowed_hosts: Vec<String>,
    allowed_programs: BTreeSet<String>,
    allowed_env: BTreeSet<String>,
    workspace_base: PathBuf,
}

impl std::fmt::Debug for Sandbox {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Sandbox")
            .field("roots", &self.roots)
            .field("allowed_programs", &self.allowed_programs)
            .finish()
    }
}

impl Sandbox {
    pub fn new(contract: &GoalContract) -> Result<Self, pangu_core::PanguError> {
        let mut forbidden = Vec::new();
        for pattern in contract.forbidden_globs() {
            forbidden.push(
                Glob::new(pattern)
                    .map_err(|e| {
                        pangu_core::PanguError::Config(format!("bad forbidden glob {pattern}: {e}"))
                    })?
                    .compile_matcher(),
            );
        }
        let mut allowed_programs: BTreeSet<String> = DEFAULT_READONLY_PROGRAMS
            .into_iter()
            .map(str::to_string)
            .collect();
        for p in contract.readonly_commands() {
            allowed_programs.insert(p.clone());
        }
        if let Some(program) = contract.verify_command().first() {
            allowed_programs.insert(program.clone());
        }
        Ok(Self {
            roots: contract.roots().to_vec(),
            forbidden,
            allowed_hosts: contract
                .allowed_hosts()
                .iter()
                .map(|h| h.to_ascii_lowercase())
                .collect(),
            allowed_programs,
            allowed_env: contract.environment().iter().cloned().collect(),
            workspace_base: contract.workspace_root().to_path_buf(),
        })
    }

    pub fn check(&self, resources: &ResourceRequest) -> SandboxDecision {
        for path in &resources.paths {
            let resolved = if path.is_absolute() {
                path.clone()
            } else {
                self.workspace_base.join(path)
            };
            let canonical = match canonical_target(&resolved) {
                Ok(p) => p,
                Err(e) => {
                    return SandboxDecision::deny(format!(
                        "path canonicalization failed for {}: {e}",
                        path.display()
                    ))
                }
            };
            if !self.roots.iter().any(|root| canonical.starts_with(root)) {
                return SandboxDecision::deny(format!(
                    "path outside frozen roots: {}",
                    canonical.display()
                ));
            }
            let rel = self
                .roots
                .iter()
                .filter_map(|r| canonical.strip_prefix(r).ok())
                .next()
                .unwrap_or(&canonical);
            let rel_str = rel.to_string_lossy().replace('\\', "/");
            if self.forbidden.iter().any(|g| g.is_match(&rel_str)) {
                return SandboxDecision::deny(format!("path matches forbidden glob: {rel_str}"));
            }
        }
        for host in &resources.hosts {
            let lower = host.to_ascii_lowercase();
            let allowed = self
                .allowed_hosts
                .iter()
                .any(|pat| host_matches(pat, &lower));
            if !allowed {
                return SandboxDecision::deny(format!("outbound host not allow-listed: {host}"));
            }
            if is_private_host(&lower) {
                return SandboxDecision::deny(format!("private/loopback host denied: {host}"));
            }
        }
        for cmd in &resources.commands {
            if let Err(reason) = self.check_command(cmd) {
                return SandboxDecision::deny(reason);
            }
        }
        for key in &resources.env_keys {
            if !self.allowed_env.contains(key) {
                return SandboxDecision::deny(format!(
                    "environment variable not frozen in contract: {key}"
                ));
            }
        }
        SandboxDecision {
            allowed: true,
            reason: None,
        }
    }

    fn check_command(&self, cmd: &CommandRequest) -> Result<(), String> {
        if cmd.program.contains('/') || cmd.program.contains('\\') || cmd.program.contains("..") {
            return Err(format!("program must be a bare name: {}", cmd.program));
        }
        if !self.allowed_programs.contains(&cmd.program) {
            return Err(format!(
                "command program not in allow-list: {}",
                cmd.program
            ));
        }
        for arg in &cmd.args {
            if arg.contains(';')
                || arg.contains('|')
                || arg.contains('`')
                || arg.contains('>')
                || arg.contains('<')
            {
                return Err(format!(
                    "shell metacharacter in argument for {}",
                    cmd.program
                ));
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SandboxDecision {
    pub allowed: bool,
    pub reason: Option<String>,
}
impl SandboxDecision {
    pub fn deny(reason: String) -> Self {
        Self {
            allowed: false,
            reason: Some(reason),
        }
    }
    pub fn allow() -> Self {
        Self {
            allowed: true,
            reason: None,
        }
    }
}

fn host_matches(pattern: &str, host: &str) -> bool {
    if let Some(suffix) = pattern.strip_prefix("*.") {
        host.ends_with(&format!(".{suffix}"))
    } else {
        pattern == host
    }
}

fn is_private_host(host: &str) -> bool {
    if host == "localhost" || host.ends_with(".localhost") {
        return true;
    }
    if let Ok(ip) = host.parse::<IpAddr>() {
        return match ip {
            IpAddr::V4(v4) => {
                v4.is_private() || v4.is_loopback() || v4.is_link_local() || v4.is_unspecified()
            }
            IpAddr::V6(v6) => v6.is_loopback() || v6.is_unspecified(),
        };
    }
    false
}

fn canonical_target(path: &Path) -> std::io::Result<PathBuf> {
    if path.exists() {
        return path.canonicalize();
    }
    let mut suffix = Vec::new();
    let mut cur = path;
    while let Some(name) = cur.file_name() {
        suffix.push(name.to_os_string());
        if let Some(parent) = cur.parent() {
            cur = parent;
        } else {
            break;
        }
    }
    if !cur.exists() {
        return std::env::current_dir()?
            .join(path)
            .canonicalize()
            .or_else(|_| path.canonicalize());
    }
    let mut base = cur.canonicalize()?;
    for part in suffix.into_iter().rev() {
        base.push(part);
    }
    Ok(base)
}
