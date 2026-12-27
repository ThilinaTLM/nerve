//! Random ids and secrets from the operating system.

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;

#[derive(Debug, thiserror::Error)]
#[error("No random bytes: {0}")]
pub struct RandomError(getrandom::Error);

pub fn bytes<const N: usize>() -> Result<[u8; N], RandomError> {
    let mut bytes = [0u8; N];
    getrandom::fill(&mut bytes).map_err(RandomError)?;
    Ok(bytes)
}

/// 32 bytes as unpadded base64url.
pub fn secret() -> Result<String, RandomError> {
    Ok(URL_SAFE_NO_PAD.encode(bytes::<32>()?))
}

pub fn hex<const N: usize>() -> Result<String, RandomError> {
    Ok(bytes::<N>()?.iter().map(|b| format!("{b:02x}")).collect())
}
