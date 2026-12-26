//! Skill：调用插件的只读模板，不实现能力本身。
//!
//! - **承诺**：强制 `## Toolchain first` 段点名插件；逐文件 SHA-256 lock 重算校验；模型只能经 `read_skill` 读文本。
//! - **不承诺**：Skill 无执行原语，不区分插件形态（static/native/wasm），被篡改技能包拒载并发 `Note` 事件。
//! - **不变量**：系统提示注入必须标注 `operator-installed` 与 `carry no permissions`。
mod lockfile;
mod package;
mod tool;

pub use lockfile::{SkillLock, SKILL_LOCK_SCHEMA};
pub use package::{install_package, read_skill_text, verify_package, SkillManifest, SkillSummary};
pub use tool::ReadSkillTool;

pub const SKILL_INDEX_LABEL: &str = "operator-installed; carry no permissions";

pub fn skill_index_prompt(summaries: &[SkillSummary]) -> String {
    if summaries.is_empty() {
        return String::new();
    }
    let mut out = format!("# Operator-installed skills\n{SKILL_INDEX_LABEL}\n\n");
    for s in summaries {
        out.push_str(&format!(
            "- {}: {} (requires tools: {})\n",
            s.name,
            s.description,
            s.plugins.join(", ")
        ));
    }
    out
}
