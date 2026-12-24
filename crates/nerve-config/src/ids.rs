/// A new `{prefix}_{ulid}`, as the TypeScript `createId` writes them.
pub(crate) fn create_id(prefix: &str) -> String {
    const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
    let mut random = [0u8; 16];
    // Without randomness ids could repeat; no server can run on such a system.
    getrandom::fill(&mut random).expect("the system has no randomness source");
    let mut time = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as u64)
        .unwrap_or_default();
    let mut encoded = [0u8; 26];
    for slot in encoded[..10].iter_mut().rev() {
        *slot = ALPHABET[(time % 32) as usize];
        time /= 32;
    }
    for (slot, byte) in encoded[10..].iter_mut().zip(random) {
        *slot = ALPHABET[(byte % 32) as usize];
    }
    format!("{prefix}_{}", String::from_utf8_lossy(&encoded))
}
