//! Approved streaming-runtime migrations. Unknown plugins stay untouched.
use anyhow::{Result, ensure};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::path::Path;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Policy {
    schema_version: u32,
    stock_dependency_version: u32,
    bundled_sha256: String,
    compatible_sha256: Vec<String>,
    upgrade_sha256: Vec<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Decision {
    Compatible,
    Upgrade,
    Foreign,
}

pub(super) fn fingerprint(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|byte| format!("{byte:02x}")).collect()
}

pub(super) fn policy(bundle: &Path) -> Result<Policy> {
    let bytes = super::read_small(&bundle.join("vfs-runtime.json"), 16 << 10)?;
    let policy: Policy = serde_json::from_slice(&bytes)?;
    ensure!(
        policy.schema_version == 1 && policy.stock_dependency_version == 1,
        "Unsupported streaming runtime policy"
    );
    ensure!(
        policy.compatible_sha256.len() <= 16 && policy.upgrade_sha256.len() <= 16,
        "Streaming runtime policy is too large"
    );
    for hash in std::iter::once(&policy.bundled_sha256)
        .chain(&policy.compatible_sha256)
        .chain(&policy.upgrade_sha256)
    {
        ensure!(
            hash.len() == 64 && hash.bytes().all(|c| c.is_ascii_hexdigit()),
            "Invalid streaming runtime identity"
        );
    }
    let native = super::read_small(&bundle.join("vise/plugins/vise-vfs.asi"), 8 << 20)?;
    ensure!(
        fingerprint(&native).eq_ignore_ascii_case(&policy.bundled_sha256),
        "Streaming runtime does not match its verified dependency policy"
    );
    Ok(policy)
}

pub(super) fn classify(bundle: &Path, installed: &[u8]) -> Result<Decision> {
    let policy = policy(bundle)?;
    let hash = fingerprint(installed);
    if hash.eq_ignore_ascii_case(&policy.bundled_sha256)
        || policy.compatible_sha256.iter().any(|v| hash.eq_ignore_ascii_case(v))
    {
        Ok(Decision::Compatible)
    } else if policy.upgrade_sha256.iter().any(|v| hash.eq_ignore_ascii_case(v)) {
        Ok(Decision::Upgrade)
    } else {
        Ok(Decision::Foreign)
    }
}
