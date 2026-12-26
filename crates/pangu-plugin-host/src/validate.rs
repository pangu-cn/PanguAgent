use crate::PluginLockEntry;
use ed25519_dalek::{Signature, Verifier, VerifyingKey};
use pangu_core::{sha256_hex, PanguError};
use pangu_plugin::validate_tool_spec;
use pangu_plugin_abi::PLUGIN_ABI_VERSION;

#[derive(Clone, Debug, Default)]
pub struct LoadPolicy {
    pub allow_dynamic: bool,
    pub wasm_enabled: bool,
    pub verify_key_hex: Option<String>,
}

#[derive(Debug)]
pub struct ValidatedArtifact {
    pub sha256: String,
    pub signature_verified: bool,
    pub abi_version: u32,
}

pub fn validate_artifact_bytes(
    entry: &PluginLockEntry,
    bytes: &[u8],
    policy: &LoadPolicy,
) -> Result<ValidatedArtifact, PanguError> {
    // 调用方先检查 allow_dynamic；本函数顺序固定为 hash → signature → abi_version。
    let actual_sha = sha256_hex(bytes);
    if !actual_sha.eq_ignore_ascii_case(&entry.sha256) {
        return Err(PanguError::HashMismatch(entry.name.clone()));
    }

    let signature_verified = if let Some(key_hex) = &policy.verify_key_hex {
        let key_bytes = hex::decode(key_hex)
            .map_err(|e| PanguError::PluginRejected(format!("invalid verify_key hex: {e}")))?;
        let key_arr: [u8; 32] = key_bytes.try_into().map_err(|_| {
            PanguError::PluginRejected("ed25519 verify_key must be 32 bytes".into())
        })?;
        let key = VerifyingKey::from_bytes(&key_arr)
            .map_err(|e| PanguError::PluginRejected(format!("invalid ed25519 public key: {e}")))?;
        let sig_hex = entry.signature.as_deref().ok_or_else(|| {
            PanguError::PluginRejected(format!("{} requires signature", entry.name))
        })?;
        let sig_bytes = hex::decode(sig_hex)
            .map_err(|e| PanguError::PluginRejected(format!("invalid signature hex: {e}")))?;
        let signature = Signature::from_slice(&sig_bytes)
            .map_err(|e| PanguError::PluginRejected(format!("malformed signature: {e}")))?;
        key.verify(bytes, &signature).map_err(|_| {
            PanguError::PluginRejected(format!("signature verification failed for {}", entry.name))
        })?;
        true
    } else {
        false
    };

    if entry.abi_version != PLUGIN_ABI_VERSION {
        return Err(PanguError::AbiMismatch {
            expected: PLUGIN_ABI_VERSION,
            found: entry.abi_version,
        });
    }
    Ok(ValidatedArtifact {
        sha256: actual_sha,
        signature_verified,
        abi_version: entry.abi_version,
    })
}

pub fn validate_exported_specs(specs: &[pangu_core::ToolSpec]) -> Result<(), PanguError> {
    if specs.is_empty() {
        return Err(PanguError::InvalidSpec(
            "plugin exported no ToolSpec".into(),
        ));
    }
    let mut names = std::collections::BTreeSet::new();
    for spec in specs {
        validate_tool_spec(spec)?;
        if !names.insert(&spec.name) {
            return Err(PanguError::InvalidSpec(format!(
                "duplicate exported tool {}",
                spec.name
            )));
        }
        if spec.risk != pangu_core::RiskLevel::ReadOnly && spec.capabilities.is_empty() {
            return Err(PanguError::InvalidSpec(format!(
                "{} lacks capability declaration consistent with risk",
                spec.name
            )));
        }
    }
    Ok(())
}
