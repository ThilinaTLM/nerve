use nerve_contracts::{TrustState, TrustedResource, TrustedResourceStatus};
use sha2::{Digest, Sha256};

/// The digest an approval of exactly these bytes records: `sha256:<hex>`.
pub fn bytes_digest(bytes: &[u8]) -> String {
    let hex: String = Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    format!("sha256:{hex}")
}

/// Prefixes a bare hex digest; a prefixed one is returned unchanged.
pub fn to_trusted_digest(hex: &str) -> String {
    if hex.starts_with("sha256:") {
        hex.to_owned()
    } else {
        format!("sha256:{hex}")
    }
}

/// The one mapping from a stored row to what the user sees: no row is `needs_review`; a
/// rejected row is `declined` whatever the content is now; a trusted row is `trusted` only for
/// the digest it names.
pub fn state_of(row: Option<&TrustedResource>, content_digest: &str) -> TrustState {
    match row {
        None => TrustState::NeedsReview,
        Some(row) if row.status == TrustedResourceStatus::Rejected => TrustState::Declined,
        Some(row) if row.content_digest == content_digest => TrustState::Trusted,
        Some(_) => TrustState::NeedsReview,
    }
}
