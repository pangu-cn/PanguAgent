use crate::context::assemble_context;
use crate::conversation::{save_snapshot, ConversationStore};
use crate::deliverable::{check_deliverables, register_deliverable_snapshot};
use crate::gate::mint_verified_action;
use crate::provider::{ChatRequest, Provider};
use pangu_boundary::{
    evaluate_static_gates, request_approval, ApprovalHandler, ApprovalRequest, Policy, Sandbox,
    StaticGateInput,
};
use pangu_budget::{BudgetLedger, PricePerMtok};
use pangu_core::{
    BoundaryLayer, EffectKind, Event, EventSink, Message, PanguError, RiskLevel, ToolCall,
};
use pangu_goal::GoalContract;
use pangu_memory::MemoryQueue;
use pangu_metacog::MetacogMonitor;
use pangu_plugin::{ToolExecutionResult, ToolSet};
use pangu_tools::{BEGIN_ACT, DELEGATE_TASK, FINISH, PROPOSE_MEMORY, SUBMIT_PLAN};
use pangu_workspace::unified_diff;
use pangu_world::WorldModel;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentPhase {
    Plan,
    Act,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunStatus {
    Complete,
    Blocked,
    BudgetExhausted,
    Failed,
    Stopped,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RunOutcome {
    pub status: RunStatus,
    pub reason: String,
    pub evidence: Vec<pangu_core::Evidence>,
    pub turns: u64,
    pub cost_usd: f64,
}

impl RunOutcome {
    pub fn status_label(&self) -> &'static str {
        match self.status {
            RunStatus::Complete => "complete",
            RunStatus::Blocked => "blocked",
            RunStatus::BudgetExhausted => "budget_exhausted",
            RunStatus::Failed => "failed",
            RunStatus::Stopped => "stopped",
        }
    }
}

type ControlOutcome = (Option<(RunStatus, String)>, bool, String);

pub struct Agent {
    contract: GoalContract,
    policy: Policy,
    sandbox: Sandbox,
    provider: Arc<dyn Provider>,
    tools: Arc<ToolSet>,
    approval: Arc<dyn ApprovalHandler>,
    sink: Arc<dyn EventSink>,
    price: Option<PricePerMtok>,
    memory: Option<MemoryQueue>,
    conversation_store: Option<ConversationStore>,
    unattended: bool,
    max_output_tokens: u64,
    run_id: Option<pangu_core::RunId>,
}

impl Agent {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        contract: GoalContract,
        policy: Policy,
        sandbox: Sandbox,
        provider: Arc<dyn Provider>,
        tools: Arc<ToolSet>,
        approval: Arc<dyn ApprovalHandler>,
        sink: Arc<dyn EventSink>,
    ) -> Result<Self, PanguError> {
        contract.validate_integrity()?;
        if provider.context_window() < contract.budget().max_input_tokens {
            return Err(PanguError::Config(format!(
                "max_input_tokens {} exceeds model context window {}",
                contract.budget().max_input_tokens,
                provider.context_window()
            )));
        }
        if provider.fallback_chain() != contract.provider_fallbacks() {
            return Err(PanguError::Config(
                "injected provider fallback chain differs from frozen GoalContract chain".into(),
            ));
        }
        let has_verify = tools.get_spec("verify").is_some();
        if has_verify != !contract.verify_command().is_empty() {
            return Err(PanguError::Config(
                "verify tool advertisement differs from frozen contract verify command".into(),
            ));
        }
        if !contract.frozen_plugins().is_empty() {
            let mut expected: Vec<String> = contract.frozen_plugins().to_vec();
            expected.sort();
            if tools.frozen_names() != expected.as_slice() {
                return Err(PanguError::Config(
                    "ToolSet differs from frozen plugin set in GoalContract".into(),
                ));
            }
        }
        let price = provider.price_per_mtok();
        let max_output_tokens = contract.budget().max_output_tokens.min(8192);
        Ok(Self {
            contract,
            policy,
            sandbox,
            provider,
            tools,
            approval,
            sink,
            price,
            memory: None,
            conversation_store: None,
            unattended: false,
            max_output_tokens,
            run_id: None,
        })
    }

    pub fn with_price(mut self, price: PricePerMtok) -> Self {
        self.price = Some(price);
        self
    }
    pub fn with_memory_queue(mut self, queue: MemoryQueue) -> Self {
        self.memory = Some(queue);
        self
    }
    pub fn with_conversation_store(mut self, store: ConversationStore) -> Self {
        self.conversation_store = Some(store);
        self
    }
    pub fn with_unattended(mut self, unattended: bool) -> Self {
        self.unattended = unattended;
        self
    }
    pub fn with_run_id(mut self, run_id: pangu_core::RunId) -> Self {
        self.run_id = Some(run_id);
        self
    }

    pub async fn run(&self) -> Result<RunOutcome, PanguError> {
        self.run_inner(0).await
    }

    async fn run_inner(&self, _depth: u8) -> Result<RunOutcome, PanguError> {
        let run_id = self.run_id.clone().unwrap_or_default();
        self.sink.emit(Event::RunStarted {
            run_id: run_id.clone(),
            contract_digest: self.contract.digest().into(),
            unattended: self.unattended,
        })?;
        let mut ledger = BudgetLedger::new(*self.contract.budget(), self.price);
        let mut history = vec![
            Message::system(self.system_prompt()),
            Message::user(self.contract.objective()),
        ];
        let mut phase = if self.contract.plan_first() {
            AgentPhase::Plan
        } else {
            AgentPhase::Act
        };
        let mut evidence: Vec<pangu_core::Evidence> = Vec::new();
        let mut recent_failures = 0usize;
        let mut world = WorldModel::default();
        let metacog = MetacogMonitor::default();
        let (final_status, final_reason) = 'outer: loop {
            if let Err(e) =
                ledger.preflight_provider_call(estimate_tokens(&history), self.max_output_tokens)
            {
                break 'outer (
                    RunStatus::BudgetExhausted,
                    format!("{}: {}", e.gate, e.detail),
                );
            }
            let window = match assemble_context(&history, self.contract.budget().max_input_tokens) {
                Ok(w) => w,
                Err(e) => break 'outer (RunStatus::BudgetExhausted, e.to_string()),
            };
            self.sink.emit(Event::ContextAssembled {
                digest: window.digest,
                omitted_messages: window.omitted_messages,
            })?;
            let response = match self
                .provider
                .chat(ChatRequest {
                    model: self.contract.model().to_string(),
                    messages: window.messages,
                    tools: self.advertised_specs(phase),
                    max_output_tokens: self.max_output_tokens,
                })
                .await
            {
                Ok(r) => r,
                Err(e) => break 'outer (RunStatus::Failed, e.to_string()),
            };
            if let Some(price) = response.price_per_mtok {
                ledger.set_price(price);
            }
            if let Err(e) = ledger.record_turn(response.usage) {
                let status = if matches!(e, PanguError::BudgetExhausted(_)) {
                    RunStatus::BudgetExhausted
                } else {
                    RunStatus::Failed
                };
                break 'outer (status, e.to_string());
            }
            if let Some(store) = &self.conversation_store {
                history.push(response.message.clone());
                save_snapshot(store, self.contract.digest(), &history)?;
                history.pop();
            }
            let calls = response.message.tool_calls.clone();
            history.push(response.message);
            if calls.is_empty() {
                break 'outer (RunStatus::Stopped, "assistant returned no tool calls and did not call finish; complete requires finish evidence".into());
            }

            for call in calls {
                self.sink.emit(Event::ToolProposed {
                    tool_call_id: call.id.clone(),
                    name: call.name.clone(),
                })?;
                if is_control(&call.name) {
                    let (stop, is_error, text) = self.handle_control(
                        &call,
                        &mut phase,
                        evidence.len(),
                        &run_id.to_string(),
                        &mut world,
                    )?;
                    history.push(Message::tool_result(call.id.clone(), text, is_error));
                    if let Some(store) = &self.conversation_store {
                        save_snapshot(store, self.contract.digest(), &history)?;
                    }
                    if let Some((status, reason)) = stop {
                        break 'outer (status, reason);
                    }
                    continue;
                }

                let Some(executor) = self.tools.executor_for(&call.name) else {
                    self.emit_block(&call, BoundaryLayer::L1, "tool not in frozen ToolSet")
                        .await?;
                    history.push(Message::tool_result(
                        call.id.clone(),
                        "tool is not registered",
                        true,
                    ));
                    continue;
                };
                if !self.contract.frozen_plugins().is_empty()
                    && !self.contract.frozen_plugins().contains(&call.name)
                {
                    self.emit_block(&call, BoundaryLayer::L1, "tool not frozen in GoalContract")
                        .await?;
                    history.push(Message::tool_result(
                        call.id.clone(),
                        "tool outside frozen plugin set",
                        true,
                    ));
                    continue;
                }

                let assessed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    executor.assess(&call)
                }));
                let resources = match assessed {
                    Ok(Ok(r)) => r,
                    Ok(Err(e)) => {
                        self.emit_block(&call, BoundaryLayer::L1, &format!("assess failed: {e}"))
                            .await?;
                        history.push(Message::tool_result(
                            call.id.clone(),
                            format!("assess failed: {e}"),
                            true,
                        ));
                        continue;
                    }
                    Err(_) => {
                        self.emit_block(&call, BoundaryLayer::L1, "plugin panicked in assess")
                            .await?;
                        history.push(Message::tool_result(
                            call.id.clone(),
                            "plugin assess panicked",
                            true,
                        ));
                        continue;
                    }
                };
                let spec = self
                    .tools
                    .get_spec(&call.name)
                    .unwrap_or_else(|| executor_spec(&self.tools, &call.name));
                let gate = evaluate_static_gates(
                    &self.contract,
                    &self.policy,
                    &self.sandbox,
                    &StaticGateInput {
                        contract: &self.contract,
                        spec: &spec,
                        resources: &resources,
                        plan_phase: phase == AgentPhase::Plan,
                        policy_ask_extra: false,
                    },
                );
                if !gate.allowed_to_ask {
                    let layer = gate.failed_layer.unwrap_or(BoundaryLayer::L2);
                    let reason = gate.reason.clone().unwrap_or_else(|| "denied".into());
                    self.emit_block(&call, layer, &reason).await?;
                    history.push(Message::tool_result(call.id.clone(), reason, true));
                    continue;
                }
                let diff_preview = if call.name == "write_file" {
                    write_preview(self.contract.workspace_root(), &call.arguments)
                } else {
                    None
                };
                let approval_req = ApprovalRequest::new(
                    call.name.clone(),
                    spec.risk,
                    format!("proposed {} call", call.name),
                    gate.policy.outcome == pangu_boundary::PolicyAction::Ask,
                    diff_preview.as_deref(),
                );
                let outcome = request_approval(
                    self.approval.as_ref(),
                    self.contract.approval_mode(),
                    &approval_req,
                )
                .await;
                if !outcome.is_granted() {
                    let reason =
                        format!("approval not granted ({outcome:?}); NoAnswer never means consent");
                    self.emit_block(&call, BoundaryLayer::L4, &reason).await?;
                    history.push(Message::tool_result(call.id.clone(), reason, true));
                    continue;
                }
                let verified =
                    mint_verified_action(call.clone(), gate, outcome, &self.contract, &self.tools)?;
                let before = if call.name == "write_file" {
                    read_existing_for_diff(self.contract.workspace_root(), &call.arguments)
                } else {
                    (None, None)
                };
                let execution_future = std::panic::AssertUnwindSafe(executor.execute(&verified));
                use futures::FutureExt;
                let result = match execution_future.catch_unwind().await {
                    Ok(r) => r,
                    Err(_) => {
                        ToolExecutionResult::error("plugin panicked during execute; action aborted")
                    }
                };
                if result.success {
                    for ev in &result.evidence {
                        evidence.push(ev.clone());
                    }
                    recent_failures = 0;
                    for ev in &result.evidence {
                        world.observe(
                            format!("tool:{}", call.name),
                            &ev.summary,
                            std::slice::from_ref(ev),
                        );
                    }
                } else {
                    recent_failures += 1;
                }
                self.sink.emit(Event::ToolFinished {
                    tool_call_id: call.id.clone(),
                    name: call.name.clone(),
                    success: result.success,
                    summary: result.content.chars().take(512).collect(),
                    evidence_count: result.evidence.len(),
                })?;
                if call.name == "write_file" {
                    if let Some(full_path) = before.0 {
                        let before_text = before.1.unwrap_or_default();
                        let after_text = std::fs::read_to_string(&full_path).unwrap_or_default();
                        let rel_label = std::path::Path::new(&full_path)
                            .strip_prefix(self.contract.workspace_root())
                            .map(|p| p.to_string_lossy().into_owned())
                            .unwrap_or(full_path);
                        let diff = unified_diff(&rel_label, &before_text, &after_text);
                        if !diff.is_empty() {
                            self.sink.emit(Event::ToolDiff {
                                tool_call_id: call.id.clone(),
                                path: rel_label,
                                unified_diff: diff.chars().take(64 * 1024).collect(),
                            })?;
                        }
                    }
                }
                let payload = serde_json::json!({ "success": result.success, "content": result.content, "evidence": result.evidence }).to_string();
                history.push(Message::tool_result(
                    call.id.clone(),
                    payload,
                    !result.success,
                ));
                if let Some(store) = &self.conversation_store {
                    save_snapshot(store, self.contract.digest(), &history)?;
                }

                let assessment =
                    metacog.assess(evidence.len(), recent_failures, self.memory.as_ref());
                if assessment.advice == pangu_metacog::MetacogAdvice::HandBack {
                    break 'outer (
                        RunStatus::Blocked,
                        format!(
                            "metacognition recommended hand-back: {}",
                            assessment.reasons.join(", ")
                        ),
                    );
                }
            }
        };

        self.sink.emit(Event::RunFinished {
            run_id,
            status: format!("{:?}", final_status).to_lowercase(),
            evidence_count: evidence.len(),
        })?;
        Ok(RunOutcome {
            status: final_status,
            reason: final_reason,
            evidence,
            turns: ledger.turns(),
            cost_usd: ledger.cost_usd(),
        })
    }

    fn handle_control(
        &self,
        call: &ToolCall,
        phase: &mut AgentPhase,
        evidence_count: usize,
        run_id: &str,
        _world: &mut WorldModel,
    ) -> Result<ControlOutcome, PanguError> {
        match call.name.as_str() {
            SUBMIT_PLAN => Ok((None, false, "plan recorded as audit data; carries no authorization".into())),
            BEGIN_ACT if self.contract.plan_first() && *phase == AgentPhase::Plan => {
                *phase = AgentPhase::Act;
                self.sink.emit(Event::PhaseChanged { phase: "act".into() })?;
                Ok((None, false, "entered act phase; each mutation still runs L1-L4 individually".into()))
            }
            BEGIN_ACT => Ok((None, true, "begin_act is only valid during a plan_first run".into())),
            FINISH => {
                let status = call.arguments.get("status").and_then(|v| v.as_str()).unwrap_or("");
                let reason = call.arguments.get("reason").and_then(|v| v.as_str()).unwrap_or("").to_string();
                match status {
                    "complete" => {
                        if evidence_count == 0 { return Ok((None, true, "complete rejected: no successful tool evidence (G1)".into())); }
                        let checks = check_deliverables(self.contract.workspace_root(), self.contract.deliverables())?;
                        let failed: Vec<_> = checks.iter().filter(|c| !c.passed).map(|c| format!("{}: {}", c.name, c.detail)).collect();
                        if !failed.is_empty() { return Ok((None, true, format!("complete rejected by deliverable gate: {}", failed.join("; ")))); }
                        register_deliverable_snapshot(self.contract.workspace_root(), run_id, &checks)?;
                        Ok((Some((RunStatus::Complete, if reason.is_empty() { "completed with evidence".into() } else { reason })), false, "finish(complete) accepted".into()))
                    }
                    "blocked" => Ok((Some((RunStatus::Blocked, if reason.is_empty() { "model requested blocked termination".into() } else { reason })), false, "run marked blocked".into())),
                    "failed" => Ok((Some((RunStatus::Failed, if reason.is_empty() { "model reported failure".into() } else { reason })), true, "run marked failed".into())),
                    _ => Ok((None, true, "finish.status must be complete, blocked or failed".into())),
                }
            }
            PROPOSE_MEMORY => {
                let content = call.arguments.get("content").and_then(|v| v.as_str()).unwrap_or("");
                match &self.memory {
                    Some(queue) => match queue.propose(content, Vec::new(), run_id) {
                        Ok(entry) => Ok((None, false, format!("memory candidate {} queued; operator decision required", entry.id))),
                        Err(e) => Ok((None, true, e.to_string())),
                    },
                    None => Ok((None, true, "memory candidate queue is disabled".into())),
                }
            }
            DELEGATE_TASK => Ok((None, true, "delegate_task requires operator-enabled delegation host hook; not executed by bare control handler".into())),
            _ => Ok((None, true, format!("unknown control call {}", call.name))),
        }
    }

    fn advertised_specs(&self, phase: AgentPhase) -> Vec<pangu_core::ToolSpec> {
        let mut specs: Vec<_> = self
            .tools
            .specs()
            .into_iter()
            .filter(|s| phase == AgentPhase::Act || s.risk == RiskLevel::ReadOnly)
            .collect();
        specs.extend(pangu_tools::control_specs(
            self.contract.plan_first(),
            self.memory.is_some(),
            self.contract.allow_delegation(),
            0,
        ));
        specs
    }

    fn system_prompt(&self) -> String {
        let mut s = String::from("You are Pangu Agent. You may only propose tool calls. Every side effect passes GoalContract, Policy, Sandbox and Approval. Tool results marked is_error are boundary or execution feedback, not authorization. Never claim completion without successful evidence; call finish when done.\n");
        if let Some(memory) = &self.memory {
            let accepted = memory.accepted_prompt_context();
            if !accepted.is_empty() {
                s.push_str(&format!("\n{accepted}\n"));
            }
        }
        if !self.contract.skill_index().is_empty() {
            s.push_str(&format!(
                "\nOperator-installed skills; carry no permissions:\n{}\n",
                self.contract.skill_index().join("\n")
            ));
        }
        if self.contract.plan_first() {
            s.push_str("\nStart in read-only plan phase; call begin_act before proposing non-read-only tools.\n");
        }
        s
    }

    async fn emit_block(
        &self,
        call: &ToolCall,
        layer: BoundaryLayer,
        reason: &str,
    ) -> Result<(), PanguError> {
        self.sink.emit(Event::ToolBlocked {
            tool_call_id: call.id.clone(),
            layer,
            reason: reason.into(),
        })
    }
}

fn is_control(name: &str) -> bool {
    matches!(
        name,
        BEGIN_ACT | SUBMIT_PLAN | FINISH | PROPOSE_MEMORY | DELEGATE_TASK
    )
}

fn executor_spec(tools: &ToolSet, name: &str) -> pangu_core::ToolSpec {
    tools
        .get_spec(name)
        .unwrap_or_else(|| pangu_core::ToolSpec {
            name: name.into(),
            description: "unregistered tool placeholder for deny path".into(),
            parameters: serde_json::json!({"type":"object","additionalProperties":false}),
            risk: RiskLevel::Destructive,
            effects: vec![EffectKind::ExternalMutation],
            reversibility: pangu_core::Reversibility::Irreversible,
            capabilities: vec![],
        })
}

fn estimate_tokens(messages: &[Message]) -> u64 {
    (messages
        .iter()
        .map(|m| m.content.chars().count() + 32)
        .sum::<usize>()
        / 4) as u64
}

fn write_preview(root: &std::path::Path, args: &serde_json::Value) -> Option<String> {
    let rel = args.get("path")?.as_str()?;
    let new_text = args.get("content")?.as_str()?;
    let path = root.join(rel);
    let old_text = std::fs::read_to_string(&path).unwrap_or_default();
    Some(unified_diff(rel, &old_text, new_text))
}

fn read_existing_for_diff(
    root: &std::path::Path,
    args: &serde_json::Value,
) -> (Option<String>, Option<String>) {
    let rel = args
        .get("path")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let path = root.join(&rel);
    let rel_path = path.to_string_lossy().into_owned();
    let text = std::fs::read_to_string(path).ok();
    (Some(rel_path), text)
}
