use pangu_core::{sha256_hex, EffectKind, PanguError, Reversibility, RiskLevel, ToolSpec};
use serde_json::{json, Value};
use std::path::{Component, Path, PathBuf};

pub(crate) fn closed_spec(
    name: &str,
    description: &str,
    risk: RiskLevel,
    effects: Vec<EffectKind>,
    reversibility: Reversibility,
    mut params: Value,
    capabilities: Vec<&str>,
) -> ToolSpec {
    if let Some(obj) = params.as_object_mut() {
        obj.insert("additionalProperties".into(), Value::Bool(false));
    }
    ToolSpec {
        name: name.into(),
        description: description.into(),
        parameters: params,
        risk,
        effects,
        reversibility,
        capabilities: capabilities.into_iter().map(str::to_string).collect(),
    }
}

pub(crate) fn req_string<'a>(args: &'a Value, key: &str) -> Result<&'a str, PanguError> {
    args.get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| PanguError::Config(format!("missing string argument `{key}`")))
}

pub(crate) fn ensure_not_forbidden(path: &Path) -> Result<(), PanguError> {
    for comp in path.components() {
        if let Component::Normal(s) = comp {
            let s = s.to_string_lossy();
            if s == ".pangu" {
                return Err(PanguError::BoundaryDenied {
                    layer: "L3".into(),
                    reason: ".pangu storage is forbidden to tool I/O".into(),
                });
            }
        }
    }
    Ok(())
}

pub(crate) fn resolve_existing(root: &Path, rel: &Path) -> Result<PathBuf, PanguError> {
    ensure_not_forbidden(rel)?;
    let root = root.canonicalize()?;
    let candidate = if rel.is_absolute() {
        rel.to_path_buf()
    } else {
        root.join(rel)
    };
    let canonical = candidate.canonicalize()?;
    if !canonical.starts_with(&root) {
        return Err(PanguError::BoundaryDenied {
            layer: "L3".into(),
            reason: format!("path escapes workspace: {}", candidate.display()),
        });
    }
    Ok(canonical)
}

pub(crate) fn resolve_for_write(root: &Path, rel: &Path) -> Result<PathBuf, PanguError> {
    ensure_not_forbidden(rel)?;
    let root = root.canonicalize()?;
    let candidate = if rel.is_absolute() {
        rel.to_path_buf()
    } else {
        root.join(rel)
    };
    let parent = candidate
        .parent()
        .ok_or_else(|| PanguError::Config("target file has no parent".into()))?;
    std::fs::create_dir_all(parent)?;
    let parent_c = parent.canonicalize()?;
    if !parent_c.starts_with(&root) {
        return Err(PanguError::BoundaryDenied {
            layer: "L3".into(),
            reason: "write parent escapes workspace".into(),
        });
    }
    if candidate.exists() && candidate.canonicalize()?.is_dir() {
        return Err(PanguError::Config(
            "cannot overwrite directory with file".into(),
        ));
    }
    Ok(parent_c.join(candidate.file_name().unwrap_or_default()))
}

pub(crate) fn sha_evidence(kind: &str, summary: String, bytes: &[u8]) -> Vec<pangu_core::Evidence> {
    vec![pangu_core::Evidence {
        kind: kind.into(),
        summary,
        reference: None,
        digest: Some(sha256_hex(bytes)),
    }]
}

pub(crate) fn schema_properties(props: Value, required: &[&str]) -> Value {
    json!({ "type": "object", "properties": props, "required": required })
}
