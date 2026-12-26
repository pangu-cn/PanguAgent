use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Subgoal {
    pub title: String,
    pub priority: u32,
    pub depends_on: Vec<usize>,
}

/// 确定性初稿拆解；模型提出的细拆可由上层作为数据传入，但不会改 GoalContract。
pub fn decompose_objective(objective: &str) -> Vec<Subgoal> {
    objective
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .enumerate()
        .map(|(idx, line)| Subgoal {
            title: line.to_string(),
            priority: idx as u32,
            depends_on: if idx == 0 { Vec::new() } else { vec![idx - 1] },
        })
        .collect()
}
