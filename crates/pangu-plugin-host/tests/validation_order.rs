use pangu_core::{PanguError, PluginKind};
use pangu_plugin_host::{create_lock_entry, validate_artifact_bytes, LoadPolicy, PluginLockEntry};
use std::path::PathBuf;

#[test]
fn rlib_is_rejected_and_hash_precedes_abi_and_signature() {
    let dir = std::env::temp_dir().join(format!("pangu-ph-{}", pangu_core::RunId::new()));
    std::fs::create_dir_all(&dir).unwrap();
    let rlib = dir.join("libexample.rlib");
    std::fs::write(&rlib, b"archive").unwrap();
    assert!(create_lock_entry(&rlib, "x", PluginKind::Native, 1).is_err());

    let entry = PluginLockEntry {
        name: "x".into(),
        kind: PluginKind::Native,
        file: PathBuf::from("x.dll"),
        sha256: "00".repeat(32),
        abi_version: 999,
        signed: true,
        signature: Some("zz".into()),
    };
    let err = validate_artifact_bytes(
        &entry,
        b"real bytes",
        &LoadPolicy {
            allow_dynamic: true,
            verify_key_hex: Some("invalid-key".into()),
            ..Default::default()
        },
    )
    .unwrap_err();
    assert!(
        matches!(err, PanguError::HashMismatch(_)),
        "hash must fail first: {err}"
    );

    let actual = pangu_core::sha256_hex(b"real bytes");
    let entry2 = PluginLockEntry {
        sha256: actual,
        abi_version: 999,
        ..entry
    };
    let err2 = validate_artifact_bytes(
        &entry2,
        b"real bytes",
        &LoadPolicy {
            allow_dynamic: true,
            ..Default::default()
        },
    )
    .unwrap_err();
    assert!(
        matches!(err2, PanguError::AbiMismatch { .. }),
        "abi follows hash: {err2}"
    );
    std::fs::remove_dir_all(dir).ok();
}
