//! 五闸门预算账本：turns、input tokens、output tokens、cost、wall-clock。
//!
//! - **承诺**：任一闸门触顶即返回明确耗尽原因；缺失价格不算免费，`cache_read_tokens` 计入输入并按输入价计费。
//! - **不承诺**：不终止进程、不编排回合；停机动作由 `pangu-agent` 执行。
//! - **不变量**：在未知价格时，下一次 provider 请求前必须以 `budget_exhausted` 失败。
use pangu_core::{BudgetLimits, PanguError, TokenUsage};
use serde::{Deserialize, Serialize};
use std::time::Instant;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PricePerMtok {
    pub input_usd: f64,
    pub output_usd: f64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BudgetExhaustion {
    pub gate: String,
    pub detail: String,
}

pub struct BudgetLedger {
    limits: BudgetLimits,
    price: Option<PricePerMtok>,
    turns: u64,
    input_tokens: u64,
    output_tokens: u64,
    cost_usd: f64,
    started_at: Instant,
}

impl BudgetLedger {
    pub fn new(limits: BudgetLimits, price: Option<PricePerMtok>) -> Self {
        Self {
            limits,
            price,
            turns: 0,
            input_tokens: 0,
            output_tokens: 0,
            cost_usd: 0.0,
            started_at: Instant::now(),
        }
    }
    pub fn limits(&self) -> &BudgetLimits {
        &self.limits
    }
    pub fn set_price(&mut self, price: PricePerMtok) {
        self.price = Some(price);
    }
    pub fn turns(&self) -> u64 {
        self.turns
    }
    pub fn cost_usd(&self) -> f64 {
        self.cost_usd
    }

    pub fn check_gates(&self) -> Result<(), BudgetExhaustion> {
        if self.turns >= self.limits.max_turns {
            return Err(self.exhaust("turns", "max_turns reached"));
        }
        if self.input_tokens >= self.limits.max_input_tokens {
            return Err(self.exhaust("input_tokens", "max_input_tokens reached"));
        }
        if self.output_tokens >= self.limits.max_output_tokens {
            return Err(self.exhaust("output_tokens", "max_output_tokens reached"));
        }
        if self.cost_usd >= self.limits.max_cost_usd {
            return Err(self.exhaust("cost", "max_cost_usd reached"));
        }
        if self.started_at.elapsed().as_secs() >= self.limits.max_wall_clock_secs {
            return Err(self.exhaust("wall_clock", "max_wall_clock_secs reached"));
        }
        Ok(())
    }

    /// 在发起 provider 请求前调用；价格未知直接拒绝，不当作 0。
    pub fn preflight_provider_call(
        &self,
        estimated_input_tokens: u64,
        max_output_tokens: u64,
    ) -> Result<(), BudgetExhaustion> {
        self.check_gates()?;
        let price = self.price.ok_or_else(|| {
            self.exhaust(
                "cost",
                "model price is unresolved; missing price is not free",
            )
        })?;
        let estimated = estimate_cost(&price, estimated_input_tokens, max_output_tokens);
        if estimated > self.limits.max_cost_usd - self.cost_usd + f64::EPSILON {
            return Err(self.exhaust(
                "cost",
                "estimated next request exceeds remaining cost budget",
            ));
        }
        Ok(())
    }

    pub fn record_turn(&mut self, usage: TokenUsage) -> Result<(), PanguError> {
        let price = self
            .price
            .ok_or_else(|| PanguError::BudgetExhausted("missing model price".into()))?;
        self.turns += 1;
        self.input_tokens += usage.input_tokens.saturating_add(usage.cache_read_tokens);
        self.output_tokens += usage.output_tokens;
        self.cost_usd += estimate_cost(
            &price,
            usage.input_tokens + usage.cache_read_tokens,
            usage.output_tokens,
        );
        self.check_gates()
            .map_err(|e| PanguError::BudgetExhausted(format!("{}: {}", e.gate, e.detail)))
    }

    pub fn remaining_limits(&self) -> BudgetLimits {
        let elapsed = self.started_at.elapsed().as_secs();
        BudgetLimits {
            max_turns: self.limits.max_turns.saturating_sub(self.turns),
            max_input_tokens: self
                .limits
                .max_input_tokens
                .saturating_sub(self.input_tokens),
            max_output_tokens: self
                .limits
                .max_output_tokens
                .saturating_sub(self.output_tokens),
            max_cost_usd: (self.limits.max_cost_usd - self.cost_usd).max(0.0),
            max_wall_clock_secs: self.limits.max_wall_clock_secs.saturating_sub(elapsed),
        }
    }
    fn exhaust(&self, gate: &str, detail: &str) -> BudgetExhaustion {
        BudgetExhaustion {
            gate: gate.into(),
            detail: detail.into(),
        }
    }
}

pub fn estimate_cost(price: &PricePerMtok, input_tokens: u64, output_tokens: u64) -> f64 {
    (input_tokens as f64 * price.input_usd + output_tokens as f64 * price.output_usd) / 1_000_000.0
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn missing_price_is_fail_closed() {
        let ledger = BudgetLedger::new(BudgetLimits::default(), None);
        assert!(ledger.preflight_provider_call(100, 100).is_err());
    }
}
