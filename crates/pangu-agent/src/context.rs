use pangu_core::{sha256_hex, Message, PanguError, Role};
use std::collections::BTreeSet;

#[derive(Clone, Debug)]
pub struct ContextWindow {
    pub messages: Vec<Message>,
    pub summary: String,
    pub omitted_messages: usize,
    pub digest: String,
}

pub fn assemble_context(
    history: &[Message],
    max_input_tokens: u64,
) -> Result<ContextWindow, PanguError> {
    if history.is_empty() {
        return Err(PanguError::BudgetExhausted(
            "cannot assemble context from empty history".into(),
        ));
    }
    let budget_chars = max_input_tokens.saturating_mul(4) as usize;
    let mut mandatory = BTreeSet::new();
    for (i, m) in history.iter().enumerate() {
        if m.role == Role::System || m.is_error || i == 0 {
            mandatory.insert(i);
        }
    }
    if let Some(first_user) = history.iter().position(|m| m.role == Role::User) {
        mandatory.insert(first_user);
    }
    let start_recent = history.len().saturating_sub(8);
    mandatory.extend(start_recent..history.len());
    add_pairing_closure(history, &mut mandatory);

    let mandatory_chars = mandatory
        .iter()
        .map(|&i| history[i].content.len() + 128)
        .sum::<usize>();
    if mandatory_chars > budget_chars {
        return Err(PanguError::BudgetExhausted(
            "mandatory context set exceeds max_input_tokens".into(),
        ));
    }
    let mut selected = mandatory.clone();
    let mut used = mandatory_chars;
    for i in (0..history.len()).rev() {
        if selected.contains(&i) {
            continue;
        }
        let size = history[i].content.len() + 128;
        if used + size <= budget_chars {
            let mut candidate = selected.clone();
            candidate.insert(i);
            add_pairing_closure(history, &mut candidate);
            let candidate_size: usize = candidate
                .iter()
                .map(|&j| history[j].content.len() + 128)
                .sum();
            if candidate_size <= budget_chars {
                selected = candidate;
                used = candidate_size;
            }
        }
    }
    let omitted: Vec<usize> = (0..history.len())
        .filter(|i| !selected.contains(i))
        .collect();
    let summary = summarize_omitted(history, &omitted);
    let mut messages: Vec<Message> = selected.iter().map(|&i| history[i].clone()).collect();
    if !summary.is_empty() {
        let insert_at = messages
            .iter()
            .take_while(|m| m.role == Role::System)
            .count();
        messages.insert(insert_at, Message::system(summary.clone()));
    }
    let refs: Vec<&Message> = selected.iter().map(|&i| &history[i]).collect();
    let digest = sha256_hex(serde_json::to_vec(&(refs, &summary))?);
    Ok(ContextWindow {
        messages,
        summary,
        omitted_messages: omitted.len(),
        digest,
    })
}

fn add_pairing_closure(history: &[Message], selected: &mut BTreeSet<usize>) {
    loop {
        let before = selected.len();
        let snapshot: Vec<usize> = selected.iter().copied().collect();
        for i in snapshot {
            for call in &history[i].tool_calls {
                for (j, m) in history.iter().enumerate() {
                    if m.tool_call_id.as_ref() == Some(&call.id) {
                        selected.insert(j);
                    }
                }
            }
            if let Some(id) = &history[i].tool_call_id {
                for (j, m) in history.iter().enumerate() {
                    if m.tool_calls.iter().any(|c| &c.id == id) {
                        selected.insert(j);
                    }
                }
            }
        }
        if selected.len() == before {
            break;
        }
    }
}

fn summarize_omitted(history: &[Message], omitted: &[usize]) -> String {
    if omitted.is_empty() {
        return String::new();
    }
    let mut lines = vec![
        "Deterministic extractive summary of omitted context (no new instructions):".to_string(),
    ];
    for &i in omitted.iter().take(20) {
        let snippet: String = history[i].content.chars().take(120).collect();
        lines.push(format!(
            "- [{i}] {:?}: {}",
            history[i].role,
            snippet.replace('\n', " ")
        ));
    }
    lines.join("\n")
}
