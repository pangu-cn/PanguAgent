use pangu_core::{EffectKind, PanguError, Reversibility, RiskLevel, ToolSpec};

pub fn validate_tool_spec(spec: &ToolSpec) -> Result<(), PanguError> {
    if spec.name.trim().is_empty() {
        return Err(PanguError::InvalidSpec("tool name is empty".into()));
    }
    if spec.description.trim().chars().count() < 12 {
        return Err(PanguError::InvalidSpec(format!(
            "{} description is missing or too vague",
            spec.name
        )));
    }
    if spec
        .parameters
        .get("additionalProperties")
        .and_then(|v| v.as_bool())
        != Some(false)
    {
        return Err(PanguError::InvalidSpec(format!(
            "{} parameters must set additionalProperties: false",
            spec.name
        )));
    }
    if spec.risk == RiskLevel::ReadOnly && spec.effects.iter().any(|e| *e != EffectKind::NoEffect) {
        return Err(PanguError::InvalidSpec(format!(
            "{} read_only tool must declare only no_effect",
            spec.name
        )));
    }
    if spec.effects.contains(&EffectKind::ExternalMutation)
        && (spec.reversibility != Reversibility::Irreversible || spec.risk < RiskLevel::NeedsHuman)
    {
        return Err(PanguError::InvalidSpec(format!(
            "{} external_mutation must be needs_human or higher and irreversible",
            spec.name
        )));
    }
    if spec.reversibility == Reversibility::Irreversible && spec.risk < RiskLevel::NeedsHuman {
        return Err(PanguError::InvalidSpec(format!(
            "{} irreversible tool cannot declare low risk",
            spec.name
        )));
    }
    Ok(())
}
