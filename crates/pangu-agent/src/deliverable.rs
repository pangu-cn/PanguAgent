use pangu_core::{sha256_hex, PanguError};
use pangu_goal::DeliverableSpec;
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DeliverableCheck {
    pub name: String,
    pub path: String,
    pub passed: bool,
    pub detail: String,
    pub sha256: Option<String>,
}

pub fn check_deliverables(
    workspace_root: &Path,
    specs: &[DeliverableSpec],
) -> Result<Vec<DeliverableCheck>, PanguError> {
    let root = workspace_root.canonicalize()?;
    let mut out = Vec::new();
    for spec in specs {
        if spec.path.is_absolute()
            || spec
                .path
                .components()
                .any(|c| matches!(c, std::path::Component::ParentDir))
        {
            return Err(PanguError::Config(format!(
                "deliverable path must be relative and clean: {}",
                spec.path.display()
            )));
        }
        let full = root.join(&spec.path);
        let result = match std::fs::read(&full) {
            Ok(bytes) if !bytes.is_empty() => {
                let kind_ok = match spec.acceptor.as_str() {
                    "json" => serde_json::from_slice::<serde_json::Value>(&bytes).is_ok(),
                    "jsonl" => std::str::from_utf8(&bytes)
                        .map(|s| {
                            s.lines()
                                .filter(|l| !l.trim().is_empty())
                                .all(|l| serde_json::from_str::<serde_json::Value>(l).is_ok())
                        })
                        .unwrap_or(false),
                    _ => true,
                };
                DeliverableCheck {
                    name: spec.name.clone(),
                    path: spec.path.display().to_string(),
                    passed: kind_ok,
                    detail: if kind_ok {
                        format!("non-empty ({} bytes)", bytes.len())
                    } else {
                        format!("{} acceptor rejected content", spec.acceptor)
                    },
                    sha256: Some(sha256_hex(&bytes)),
                }
            }
            Ok(_) => DeliverableCheck {
                name: spec.name.clone(),
                path: spec.path.display().to_string(),
                passed: false,
                detail: "deliverable is empty".into(),
                sha256: None,
            },
            Err(e) => DeliverableCheck {
                name: spec.name.clone(),
                path: spec.path.display().to_string(),
                passed: false,
                detail: format!("deliverable unreadable: {e}"),
                sha256: None,
            },
        };
        out.push(result);
    }
    Ok(out)
}

pub(crate) fn register_deliverable_snapshot(
    workspace_root: &Path,
    run_id: &str,
    checks: &[DeliverableCheck],
) -> Result<(), PanguError> {
    if checks.is_empty() || !checks.iter().all(|c| c.passed) {
        return Ok(());
    }
    let dir = workspace_root.join(".pangu/deliverables");
    std::fs::create_dir_all(&dir)?;
    std::fs::write(
        dir.join(format!("{run_id}.json")),
        serde_json::to_vec_pretty(checks)?,
    )?;
    Ok(())
}
