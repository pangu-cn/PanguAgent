use crate::lockfile::{SkillLock, LOCK_FILE_NAME, SKILL_LOCK_SCHEMA};
use pangu_core::{sha256_hex, PanguError};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillManifest {
    pub name: String,
    pub description: String,
    pub plugins: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillSummary {
    pub name: String,
    pub description: String,
    pub plugins: Vec<String>,
}

pub fn verify_package(root: impl AsRef<Path>) -> Result<SkillManifest, PanguError> {
    let root = root.as_ref();
    let text = std::fs::read_to_string(root.join(".pangu-skill.lock.json"))
        .map_err(|e| PanguError::PluginRejected(format!("missing skill lock: {e}")))?;
    let lock: SkillLock = serde_json::from_str(&text)?;
    if lock.schema != SKILL_LOCK_SCHEMA {
        return Err(PanguError::PluginRejected(
            "unsupported skill lock schema".into(),
        ));
    }
    let actual = hash_files(root)?;
    if actual != lock.files {
        return Err(PanguError::HashMismatch(format!(
            "skill {} files changed since lock",
            lock.package
        )));
    }
    parse_manifest(root)
}

pub fn parse_manifest(root: &Path) -> Result<SkillManifest, PanguError> {
    let body = std::fs::read_to_string(root.join("SKILL.md"))?;
    let plugins = extract_toolchain(&body)?;
    if plugins.is_empty() {
        return Err(PanguError::Config(
            "Skill ## Toolchain first section must name at least one plugin".into(),
        ));
    }
    let name = root
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "skill".into());
    let description = body
        .lines()
        .find(|l| !l.trim().is_empty() && !l.starts_with('#'))
        .unwrap_or("Plugin invocation template")
        .trim()
        .to_string();
    Ok(SkillManifest {
        name,
        description,
        plugins,
    })
}

fn extract_toolchain(markdown: &str) -> Result<Vec<String>, PanguError> {
    let mut in_section = false;
    let mut plugins = BTreeSet::new();
    for line in markdown.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("## ") {
            in_section = trimmed == "## Toolchain first";
            continue;
        }
        if in_section && trimmed.starts_with('-') {
            if let Some(first) = trimmed.split('`').nth(1) {
                if is_plugin_token(first) {
                    plugins.insert(first.to_string());
                    continue;
                }
            }
            let raw = trimmed
                .trim_start_matches('-')
                .split_whitespace()
                .next()
                .unwrap_or("");
            let token = raw.trim_matches(|c: char| c == '`' || c == ':' || c == ',');
            if is_plugin_token(token) {
                plugins.insert(token.to_string());
            }
        }
    }
    Ok(plugins.into_iter().collect())
}

fn is_plugin_token(s: &str) -> bool {
    !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

pub fn install_package(
    source: impl AsRef<Path>,
    destination: impl AsRef<Path>,
) -> Result<SkillManifest, PanguError> {
    let source = source.as_ref();
    let dest = destination.as_ref();
    let manifest = parse_manifest(source)?;
    if dest.exists() {
        return Err(PanguError::Config(format!(
            "skill destination already exists: {}",
            dest.display()
        )));
    }
    copy_skill_files(source, dest)?;
    let files = hash_files(dest)?;
    let lock = SkillLock {
        schema: SKILL_LOCK_SCHEMA.into(),
        package: manifest.name.clone(),
        files,
    };
    std::fs::write(
        dest.join(LOCK_FILE_NAME),
        serde_json::to_string_pretty(&lock)?,
    )?;
    verify_package(dest)
}

pub fn read_skill_text(root: impl AsRef<Path>, max_bytes: usize) -> Result<String, PanguError> {
    verify_package(&root)?;
    let bytes = std::fs::read(root.as_ref().join("SKILL.md"))?;
    if bytes.len() > max_bytes {
        return Err(PanguError::Config(format!(
            "SKILL.md exceeds {max_bytes} bytes"
        )));
    }
    String::from_utf8(bytes).map_err(|_| PanguError::Config("SKILL.md is not UTF-8".into()))
}

fn copy_skill_files(src: &Path, dst: &Path) -> Result<(), PanguError> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        if entry.file_name().to_string_lossy() == LOCK_FILE_NAME {
            continue;
        }
        let ft = entry.file_type()?;
        if ft.is_symlink() {
            return Err(PanguError::PluginRejected(
                "skill packages must not contain symlinks".into(),
            ));
        }
        let target = dst.join(entry.file_name());
        if ft.is_dir() {
            copy_skill_files(&entry.path(), &target)?;
        } else if ft.is_file() {
            std::fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

fn hash_files(root: &Path) -> Result<BTreeMap<String, String>, PanguError> {
    fn walk(base: &Path, dir: &Path, out: &mut BTreeMap<String, String>) -> Result<(), PanguError> {
        for entry in std::fs::read_dir(dir)? {
            let entry = entry?;
            if entry.file_name().to_string_lossy() == LOCK_FILE_NAME {
                continue;
            }
            let ft = entry.file_type()?;
            if ft.is_symlink() {
                return Err(PanguError::HashMismatch(
                    "unexpected symlink in skill package".into(),
                ));
            }
            let rel = entry
                .path()
                .strip_prefix(base)
                .map_err(|_| PanguError::Integrity("strip_prefix".into()))?
                .to_string_lossy()
                .replace('\\', "/");
            if ft.is_dir() {
                walk(base, &entry.path(), out)?;
            } else if ft.is_file() {
                out.insert(rel, sha256_hex(std::fs::read(entry.path())?));
            }
        }
        Ok(())
    }
    let mut out = BTreeMap::new();
    walk(root, root, &mut out)?;
    Ok(out)
}
