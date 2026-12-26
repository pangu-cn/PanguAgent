//! 目标契约：run 开始时冻结工作区、预算、审批、插件集与网络限制。
//!
//! - **承诺**：`GoalContract` 没有运行时修改接口，带完整性 digest；子 contract 只能收窄或保持父边界。
//! - **不承诺**：不拆解执行工具、不创建 `VerifiedAction`、不修改审批结果。
//! - **不变量**：digest 校验失败或子 contract 加宽一律拒绝。
mod contract;
mod decompose;

pub use contract::{DeliverableSpec, GoalContract, GoalDraft};
pub use decompose::{decompose_objective, Subgoal};
