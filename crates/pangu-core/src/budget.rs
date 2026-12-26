use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct BudgetLimits {
    pub max_turns: u64,
    pub max_input_tokens: u64,
    pub max_output_tokens: u64,
    pub max_cost_usd: f64,
    pub max_wall_clock_secs: u64,
}

impl Default for BudgetLimits {
    fn default() -> Self {
        Self {
            max_turns: 30,
            max_input_tokens: 100_000,
            max_output_tokens: 16_384,
            max_cost_usd: 1.0,
            max_wall_clock_secs: 600,
        }
    }
}

impl BudgetLimits {
    pub fn is_within(&self, parent: &Self) -> bool {
        self.max_turns <= parent.max_turns
            && self.max_input_tokens <= parent.max_input_tokens
            && self.max_output_tokens <= parent.max_output_tokens
            && self.max_cost_usd <= parent.max_cost_usd
            && self.max_wall_clock_secs <= parent.max_wall_clock_secs
    }
}
