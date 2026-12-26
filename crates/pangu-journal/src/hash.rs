use crate::JournalRecord;
use pangu_core::{sha256_hex, PanguError};

pub const GENESIS_HASH: &str = "0000000000000000000000000000000000000000000000000000000000000000";

pub fn compute_record_hash(record: &JournalRecord) -> Result<String, PanguError> {
    let mut value = serde_json::to_value(record)?;
    if let Some(obj) = value.as_object_mut() {
        obj.remove("sha256");
    }
    Ok(sha256_hex(serde_json::to_vec(&value)?))
}
