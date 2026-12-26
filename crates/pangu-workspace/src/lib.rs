//! 工作区副本、unified diff 备案与操作者回档/合并；另含实验性 checkpoint 类型。
//!
//! - **承诺**：所有回档/合并/回滚入口要求显式 `OperatorConfirmation` typed token，只作用于工作区文件。
//! - **不承诺**：不提供 OS 级隔离；workspace diff 不等于跨运行事务 checkpoint；Git checkpoint backend 未实现。
//! - **不变量**：`revert` / `apply` / `rollback` 不暴露为模型工具，模型请求路径不得构造 `OperatorConfirmation`。
mod checkpoint;
mod copy;
mod diff;

pub use checkpoint::{
    inspect_artifact_root, CheckpointBackend, CheckpointConfig, CheckpointRecord, InspectReport,
};
pub use copy::{WorkspaceCopy, DEFAULT_COPY_EXCLUDES};
pub use diff::{revert_from_diff_events, unified_diff, DiffRecord};

use pangu_core::PanguError;

/// 只能由操作者 CLI / UI 代码路径显式创建，绝不作为工具参数暴露。
#[derive(Clone, Copy, Debug)]
pub struct OperatorConfirmation(());
impl OperatorConfirmation {
    pub fn explicit_operator_action() -> Self {
        Self(())
    }
    pub(crate) fn check(self) -> Result<(), PanguError> {
        Ok(())
    }
}

/// 操作者确认后把副本中的普通文件覆盖回原工作区（跳过 `.git/.pangu/target` 与符号链接）。
pub fn apply_copy_to_source(
    source_root: &std::path::Path,
    copy_root: &std::path::Path,
    confirmation: OperatorConfirmation,
) -> Result<usize, PanguError> {
    confirmation.check()?;
    let source = source_root.canonicalize()?;
    let copy = copy_root.canonicalize()?;
    fn walk(
        source: &std::path::Path,
        base: &std::path::Path,
        dir: &std::path::Path,
        count: &mut usize,
    ) -> Result<(), PanguError> {
        for entry in std::fs::read_dir(dir)? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if matches!(name.as_str(), ".git" | ".pangu" | "target") {
                continue;
            }
            let ft = entry.file_type()?;
            if ft.is_symlink() {
                continue;
            }
            let rel = entry
                .path()
                .strip_prefix(base)
                .map_err(|_| PanguError::Integrity("strip_prefix".into()))?
                .to_path_buf();
            let dest = source.join(rel);
            if ft.is_dir() {
                std::fs::create_dir_all(&dest)?;
                walk(source, base, &entry.path(), count)?;
            } else if ft.is_file() {
                if let Some(p) = dest.parent() {
                    std::fs::create_dir_all(p)?;
                }
                std::fs::copy(entry.path(), dest)?;
                *count += 1;
            }
        }
        Ok(())
    }
    let mut count = 0;
    walk(&source, &copy, &copy, &mut count)?;
    Ok(count)
}
