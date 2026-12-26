use crate::{unified_diff, DiffRecord, OperatorConfirmation};
use pangu_core::{sha256_hex, PanguError, RunId};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub const DEFAULT_COPY_EXCLUDES: [&str; 3] = [".git", ".pangu", "target"];

#[derive(Debug)]
pub struct WorkspaceCopy {
    pub source_root: PathBuf,
    pub copy_root: PathBuf,
    baseline: BTreeMap<String, Option<Vec<u8>>>,
    snapshots: BTreeMap<u64, BTreeMap<String, Option<Vec<u8>>>>,
    diffs: Vec<DiffRecord>,
}

impl WorkspaceCopy {
    pub fn create(
        source_root: impl AsRef<Path>,
        pangu_dir: impl AsRef<Path>,
        run_id: &RunId,
    ) -> Result<Self, PanguError> {
        let source_root = source_root.as_ref().canonicalize()?;
        let copy_root = pangu_dir.as_ref().join(format!("workspace-{run_id}"));
        if copy_root.exists() {
            std::fs::remove_dir_all(&copy_root)?;
        }
        std::fs::create_dir_all(&copy_root)?;
        copy_tree(&source_root, &copy_root)?;
        let baseline = snapshot_files(&copy_root)?;
        let mut snapshots = BTreeMap::new();
        snapshots.insert(0, baseline.clone());
        Ok(Self {
            source_root,
            copy_root,
            baseline,
            snapshots,
            diffs: Vec::new(),
        })
    }

    pub fn baseline(&self) -> &BTreeMap<String, Option<Vec<u8>>> {
        &self.baseline
    }
    pub fn diffs(&self) -> &[DiffRecord] {
        &self.diffs
    }

    pub fn capture_diff(&mut self) -> Result<Vec<DiffRecord>, PanguError> {
        let current = snapshot_files(&self.copy_root)?;
        let prev = self
            .snapshots
            .values()
            .next_back()
            .cloned()
            .unwrap_or_else(|| self.baseline.clone());
        let mut seq = self.diffs.last().map(|d| d.seq).unwrap_or(0) + 1;
        let mut produced = Vec::new();
        let mut keys: Vec<String> = prev.keys().chain(current.keys()).cloned().collect();
        keys.sort();
        keys.dedup();
        for path in keys {
            let before = prev.get(&path).and_then(|v| v.as_ref());
            let after = current.get(&path).and_then(|v| v.as_ref());
            if before.map(Vec::as_slice) != after.map(Vec::as_slice) {
                let b = before
                    .map(|v| String::from_utf8_lossy(v))
                    .unwrap_or_default();
                let a = after
                    .map(|v| String::from_utf8_lossy(v))
                    .unwrap_or_default();
                let record = DiffRecord {
                    seq,
                    path: path.clone(),
                    before_sha256: sha256_hex(before.map(Vec::as_slice).unwrap_or(&[])),
                    after_sha256: sha256_hex(after.map(Vec::as_slice).unwrap_or(&[])),
                    unified_diff: unified_diff(&path, &b, &a),
                };
                produced.push(record.clone());
                self.diffs.push(record);
                seq += 1;
            }
        }
        self.snapshots.insert(seq, current);
        Ok(produced)
    }

    pub fn revert_to(
        &self,
        seq: u64,
        confirmation: OperatorConfirmation,
    ) -> Result<(), PanguError> {
        confirmation.check()?;
        let snapshot = self
            .snapshots
            .get(&seq)
            .ok_or_else(|| PanguError::Config(format!("unknown workspace diff seq {seq}")))?;
        restore_snapshot(&self.copy_root, snapshot)
    }

    pub fn apply_to_source(&self, confirmation: OperatorConfirmation) -> Result<usize, PanguError> {
        confirmation.check()?;
        let current = snapshot_files(&self.copy_root)?;
        let mut changed = 0;
        for (rel, content) in &current {
            if self.baseline.get(rel) != Some(content) {
                let dest = self.source_root.join(rel);
                if let Some(parent) = dest.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                match content {
                    Some(bytes) => std::fs::write(dest, bytes)?,
                    None if dest.exists() => std::fs::remove_file(dest)?,
                    None => {}
                }
                changed += 1;
            }
        }
        Ok(changed)
    }
}

fn should_skip(rel: &Path) -> bool {
    rel.components().any(|c| {
        let s = c.as_os_str().to_string_lossy();
        DEFAULT_COPY_EXCLUDES.contains(&s.as_ref())
    })
}

fn copy_tree(src: &Path, dst: &Path) -> Result<(), PanguError> {
    fn walk(base: &Path, dir: &Path, root_dst: &Path) -> Result<(), PanguError> {
        for entry in std::fs::read_dir(dir)? {
            let entry = entry?;
            let rel = entry
                .path()
                .strip_prefix(base)
                .map_err(|_| PanguError::Integrity("strip_prefix failed".into()))?
                .to_path_buf();
            if should_skip(&rel) {
                continue;
            }
            let target = root_dst.join(&rel);
            let ft = entry.file_type()?;
            if ft.is_symlink() {
                continue;
            }
            if ft.is_dir() {
                std::fs::create_dir_all(&target)?;
                walk(base, &entry.path(), root_dst)?;
            } else if ft.is_file() {
                if let Some(p) = target.parent() {
                    std::fs::create_dir_all(p)?;
                }
                std::fs::copy(entry.path(), target)?;
            }
        }
        Ok(())
    }
    walk(src, src, dst)
}

fn snapshot_files(root: &Path) -> Result<BTreeMap<String, Option<Vec<u8>>>, PanguError> {
    let mut out = BTreeMap::new();
    fn walk(
        base: &Path,
        dir: &Path,
        out: &mut BTreeMap<String, Option<Vec<u8>>>,
    ) -> Result<(), PanguError> {
        for entry in std::fs::read_dir(dir)? {
            let entry = entry?;
            let rel = entry
                .path()
                .strip_prefix(base)
                .map_err(|_| PanguError::Integrity("strip_prefix".into()))?
                .to_path_buf();
            if should_skip(&rel) {
                continue;
            }
            let ft = entry.file_type()?;
            if ft.is_symlink() {
                continue;
            }
            if ft.is_dir() {
                walk(base, &entry.path(), out)?;
            } else if ft.is_file() {
                out.insert(
                    rel.to_string_lossy().replace('\\', "/"),
                    Some(std::fs::read(entry.path())?),
                );
            }
        }
        Ok(())
    }
    walk(root, root, &mut out)?;
    Ok(out)
}

fn restore_snapshot(
    root: &Path,
    snapshot: &BTreeMap<String, Option<Vec<u8>>>,
) -> Result<(), PanguError> {
    let current = snapshot_files(root)?;
    for rel in current.keys() {
        if !snapshot.contains_key(rel) {
            let p = root.join(rel);
            if p.exists() {
                std::fs::remove_file(p)?;
            }
        }
    }
    for (rel, content) in snapshot {
        if let Some(bytes) = content {
            let dest = root.join(rel);
            if let Some(parent) = dest.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::write(dest, bytes)?;
        }
    }
    Ok(())
}
