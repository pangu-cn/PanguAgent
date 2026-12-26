use globset::Glob;
use pangu_core::{ResourceRequest, RiskLevel, ToolSpec};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PolicyAction {
    Allow,
    #[default]
    Deny,
    Ask,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct PolicyRule {
    pub name: String,
    pub action: PolicyAction,
    pub tool_patterns: Vec<String>,
    pub max_risk: Option<RiskLevel>,
    pub paths: Vec<String>,
    pub hosts: Vec<String>,
}
impl PolicyRule {
    fn matches(&self, spec: &ToolSpec, resources: &ResourceRequest, workspace: &Path) -> bool {
        let tool_ok = self
            .tool_patterns
            .iter()
            .any(|pat| wildcard_match(pat, &spec.name));
        let risk_ok = self.max_risk.map(|m| spec.risk <= m).unwrap_or(true);
        let paths_ok = if self.paths.is_empty() {
            true
        } else {
            !resources.paths.is_empty()
                && resources.paths.iter().all(|p| {
                    let rel = p
                        .strip_prefix(workspace)
                        .unwrap_or(p)
                        .to_string_lossy()
                        .replace('\\', "/");
                    self.paths
                        .iter()
                        .any(|pat| glob_match(pat, &rel) || glob_match(pat, &p.to_string_lossy()))
                })
        };
        let hosts_ok = if self.hosts.is_empty() {
            true
        } else {
            !resources.hosts.is_empty()
                && resources.hosts.iter().all(|h| {
                    self.hosts.iter().any(|pat| {
                        wildcard_match(&pat.to_ascii_lowercase(), &h.to_ascii_lowercase())
                    })
                })
        };
        tool_ok && risk_ok && paths_ok && hosts_ok
    }
}

#[derive(Clone, Debug, Default)]
pub struct Policy {
    rules: Vec<PolicyRule>,
}

impl Policy {
    pub fn new(rules: Vec<PolicyRule>) -> Self {
        Self { rules }
    }
    pub fn default_deny() -> Self {
        Self::default()
    }
    pub fn rules(&self) -> &[PolicyRule] {
        &self.rules
    }

    pub fn evaluate(
        &self,
        spec: &ToolSpec,
        resources: &ResourceRequest,
        workspace: &Path,
    ) -> PolicyDecision {
        let mut trace: Vec<RuleEvaluation> = self
            .rules
            .iter()
            .enumerate()
            .map(|(i, rule)| RuleEvaluation {
                rule: rule_label(rule, i),
                status: RuleTraceStatus::NoMatch,
                detail: String::new(),
            })
            .collect();
        // deny 规则全量优先
        let deny_matches: Vec<usize> = self
            .rules
            .iter()
            .enumerate()
            .filter(|(_, r)| {
                r.action == PolicyAction::Deny && r.matches(spec, resources, workspace)
            })
            .map(|(i, _)| i)
            .collect();
        if !deny_matches.is_empty() {
            let first = deny_matches[0];
            for (i, rule) in self.rules.iter().enumerate() {
                if deny_matches.contains(&i) {
                    trace[i].status = if i == first {
                        RuleTraceStatus::Decided
                    } else {
                        RuleTraceStatus::Shadowed
                    };
                    trace[i].detail = "deny rule matched".into();
                } else if rule.matches(spec, resources, workspace) {
                    trace[i].status = RuleTraceStatus::Shadowed;
                    trace[i].detail = "shadowed by deny-first rule".into();
                }
            }
            return PolicyDecision {
                outcome: PolicyAction::Deny,
                matched_rule: Some(trace[first].rule.clone()),
                trace,
            };
        }
        // 非 deny 按配置顺序首个匹配生效
        for (i, rule) in self.rules.iter().enumerate() {
            if rule.matches(spec, resources, workspace) {
                trace[i].status = RuleTraceStatus::Decided;
                trace[i].detail = format!("{:?}", rule.action).to_lowercase();
                for (j, later) in self.rules.iter().enumerate().skip(i + 1) {
                    if later.matches(spec, resources, workspace) {
                        trace[j].status = RuleTraceStatus::Shadowed;
                        trace[j].detail = "shadowed by earlier non-deny rule".into();
                    }
                }
                return PolicyDecision {
                    outcome: rule.action,
                    matched_rule: Some(trace[i].rule.clone()),
                    trace,
                };
            }
        }
        for item in &mut trace {
            if item.status == RuleTraceStatus::NoMatch {
                item.detail = "rule did not match".into();
            }
        }
        PolicyDecision {
            outcome: PolicyAction::Deny,
            matched_rule: None,
            trace,
        }
    }
}

fn rule_label(rule: &PolicyRule, idx: usize) -> String {
    if rule.name.trim().is_empty() {
        format!("rule-{idx}")
    } else {
        rule.name.clone()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RuleTraceStatus {
    Decided,
    MatchedButRefused,
    Shadowed,
    NoMatch,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuleEvaluation {
    pub rule: String,
    pub status: RuleTraceStatus,
    pub detail: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PolicyDecision {
    pub outcome: PolicyAction,
    pub matched_rule: Option<String>,
    pub trace: Vec<RuleEvaluation>,
}

fn wildcard_match(pattern: &str, value: &str) -> bool {
    if pattern == "*" {
        return true;
    }
    if !pattern.contains('*') && !pattern.contains('?') {
        return pattern == value;
    }
    Glob::new(pattern)
        .map(|g| g.compile_matcher().is_match(value))
        .unwrap_or(false)
}

fn glob_match(pattern: &str, value: &str) -> bool {
    Glob::new(pattern)
        .map(|g| g.compile_matcher().is_match(value))
        .unwrap_or(false)
}
