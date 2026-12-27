//! Sortable ids of stored entities: a prefix, 10 Crockford characters of the
//! time and 16 random ones. Ids of the transport are UUIDs and live in
//! `nerve-protocol`.

const CROCKFORD: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// `<prefix>_<time><random>`. The caller supplies the clock and the randomness.
pub fn create(prefix: &str, unix_ms: u64, random: [u8; 16]) -> String {
    let mut id = String::with_capacity(prefix.len() + 27);
    id.push_str(prefix);
    id.push('_');
    for shift in (0..10).rev() {
        id.push(CROCKFORD[((unix_ms >> (shift * 5)) % 32) as usize] as char);
    }
    for byte in random {
        id.push(CROCKFORD[usize::from(byte % 32)] as char);
    }
    id
}
