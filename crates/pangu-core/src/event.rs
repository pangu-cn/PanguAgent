use crate::{CheckpointId, EventId, RunId, ToolCallId};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PluginKind {
    Static,
    Native,
    Wasm,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum BoundaryLayer {
    L1,
    L2,
    L3,
    L4,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Event {
    RunStarted {
        run_id: RunId,
        contract_digest: String,
        unattended: bool,
    },
    RunFinished {
        run_id: RunId,
        status: String,
        evidence_count: usize,
    },
    ToolProposed {
        tool_call_id: ToolCallId,
        name: String,
    },
    ToolBlocked {
        tool_call_id: ToolCallId,
        layer: BoundaryLayer,
        reason: String,
    },
    ToolFinished {
        tool_call_id: ToolCallId,
        name: String,
        success: bool,
        summary: String,
        evidence_count: usize,
    },
    ToolDiff {
        tool_call_id: ToolCallId,
        path: String,
        unified_diff: String,
    },
    PhaseChanged {
        phase: String,
    },
    ContextAssembled {
        digest: String,
        omitted_messages: usize,
    },
    ProviderSwitched {
        from: String,
        to: String,
        model: String,
    },
    Note {
        message: String,
    },
    MemoryProposed {
        proposal_id: String,
    },
    MemoryStatusChanged {
        proposal_id: String,
        status: String,
    },
    CheckpointCreated {
        checkpoint_id: CheckpointId,
    },
    PluginLoaded {
        name: String,
        kind: PluginKind,
        sha256: Option<String>,
        signed: bool,
        abi_version: Option<u32>,
    },
    PluginRejected {
        name: String,
        kind: PluginKind,
        stage: String,
        reason: String,
    },
    PluginUnloaded {
        name: String,
        kind: PluginKind,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EventEnvelope {
    pub event_id: EventId,
    pub event: Event,
}
