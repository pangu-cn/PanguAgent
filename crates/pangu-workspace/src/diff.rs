use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiffRecord {
    pub seq: u64,
    pub path: String,
    pub before_sha256: String,
    pub after_sha256: String,
    pub unified_diff: String,
}

pub fn unified_diff(path: &str, before: &str, after: &str) -> String {
    if before == after {
        return String::new();
    }
    let before_lines: Vec<&str> = before.lines().collect();
    let after_lines: Vec<&str> = after.lines().collect();
    let mut out = format!(
        "--- a/{path}\n+++ b/{path}\n@@ -1,{} +1,{} @@\n",
        before_lines.len(),
        after_lines.len()
    );
    for line in before_lines {
        out.push('-');
        out.push_str(line);
        out.push('\n');
    }
    for line in after_lines {
        out.push('+');
        out.push_str(line);
        out.push('\n');
    }
    out
}

/// 从已验证 Journal 的 `ToolDiff`（全文件 unified diff 格式）反向还原来到 `target_journal_seq`。
pub fn revert_from_diff_events(
    journal_path: &std::path::Path,
    copy_root: &std::path::Path,
    target_journal_seq: u64,
    confirmation: crate::OperatorConfirmation,
) -> Result<usize, pangu_core::PanguError> {
    confirmation.check()?;
    let records = pangu_journal::read_and_verify(journal_path)?;
    let root = copy_root.canonicalize()?;
    let mut touched = std::collections::BTreeSet::new();
    let diffs: Vec<(u64, &str)> = records
        .iter()
        .filter_map(|r| match &r.event {
            pangu_core::Event::ToolDiff {
                path, unified_diff, ..
            } if r.seq > target_journal_seq => Some((r.seq, unified_diff.as_str())),
            _ => None,
        })
        .collect();
    for (_, diff) in diffs.into_iter().rev() {
        let mut rel = None;
        let mut before_lines = Vec::new();
        for line in diff.lines() {
            if let Some(rest) = line.strip_prefix("--- a/") {
                rel = Some(rest.to_string());
            } else if line.starts_with("--- ") || line.starts_with("+++ ") || line.starts_with("@@")
            {
                continue;
            } else if let Some(rest) = line.strip_prefix('-') {
                before_lines.push(rest);
            }
        }
        let Some(rel) = rel else {
            continue;
        };
        if rel.starts_with('/') || rel.split('/').any(|c| c == ".." || c == ".pangu") {
            return Err(pangu_core::PanguError::Integrity(
                "unsafe path in diff event".into(),
            ));
        }
        let dest = root.join(&rel);
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent)?;
        }
        if before_lines.is_empty() {
            if dest.exists() {
                std::fs::remove_file(&dest)?;
            }
        } else {
            std::fs::write(&dest, before_lines.join("\n") + "\n")?;
        }
        touched.insert(rel);
    }
    Ok(touched.len())
}
