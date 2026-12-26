use crate::{GoalContract, ToolSet};
use pangu_boundary::{ApprovalOutcome, GateDecision};
use pangu_core::{PanguError, ToolCall};
use pangu_plugin::VerifiedAction;

pub(crate) fn mint_verified_action(
    call: ToolCall,
    gate: GateDecision,
    approval: ApprovalOutcome,
    contract: &GoalContract,
    _tools: &ToolSet,
) -> Result<VerifiedAction, PanguError> {
    contract.validate_integrity()?;
    VerifiedAction::issue(
        call,
        gate,
        approval,
        contract.digest(),
        contract.workspace_root().to_path_buf(),
    )
}
