use thiserror::Error;

#[derive(Debug, Error)]
pub enum PanguError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("configuration error: {0}")]
    Config(String),
    #[error("boundary denied at {layer}: {reason}")]
    BoundaryDenied { layer: String, reason: String },
    #[error("budget exhausted: {0}")]
    BudgetExhausted(String),
    #[error("approval denied: {0}")]
    ApprovalDenied(String),
    #[error("invalid tool specification: {0}")]
    InvalidSpec(String),
    #[error("plugin rejected: {0}")]
    PluginRejected(String),
    #[error("hash mismatch: {0}")]
    HashMismatch(String),
    #[error("ABI mismatch: expected {expected}, found {found}")]
    AbiMismatch { expected: u32, found: u32 },
    #[error("journal integrity error: {0}")]
    Integrity(String),
    #[error("capability unavailable: {0}")]
    Unavailable(String),
}

pub type PanguResult<T> = Result<T, PanguError>;
