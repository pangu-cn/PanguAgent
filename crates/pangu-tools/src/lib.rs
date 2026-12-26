//! 内置静态插件：`read_file`、`list_dir`、`search`、`write_file`、`http_fetch`、`run_command`、`git_diff`、`verify`、`commit_lint`、`redact` 与 opt-in 浏览器声明。
//!
//! - **承诺**：所有 `execute` 只接收 `&VerifiedAction`，路径在工作区根内二次 canonical 校验；失败返回结构化结果而不 panic。
//! - **不承诺**：`assess` 无副作用；不提供通用 shell；`verify` 只在冻结命令非空时广告；浏览器默认不出现在工具表。
//! - **不变量**：`.pangu/` 对文件工具不可达；`run_command` 无 shell；`http_fetch` 仅 GET、禁重定向和私网目标。
mod browser;
mod control;
mod fs_tools;
mod net_exec;
mod text_tools;
mod util;

pub use browser::browser_tools;
pub use control::{control_specs, BEGIN_ACT, DELEGATE_TASK, FINISH, PROPOSE_MEMORY, SUBMIT_PLAN};
pub use fs_tools::{ListDirTool, ReadFileTool, SearchTool, WriteFileTool};
pub use net_exec::{GitDiffTool, HttpFetchTool, RunCommandTool, VerifyTool};
pub use text_tools::{CommitLintTool, RedactTool};

use pangu_plugin::ToolExecutor;
use std::sync::Arc;

pub fn builtin_tools(
    verify_command: &[String],
    browser_enabled: bool,
) -> Vec<Arc<dyn ToolExecutor>> {
    let mut tools: Vec<Arc<dyn ToolExecutor>> = vec![
        Arc::new(ReadFileTool),
        Arc::new(ListDirTool),
        Arc::new(SearchTool),
        Arc::new(WriteFileTool),
        Arc::new(HttpFetchTool),
        Arc::new(RunCommandTool),
        Arc::new(GitDiffTool),
        Arc::new(CommitLintTool),
        Arc::new(RedactTool),
    ];
    if !verify_command.is_empty() {
        tools.push(Arc::new(VerifyTool::new(verify_command.to_vec())));
    }
    tools.extend(browser_tools(browser_enabled));
    tools
}
