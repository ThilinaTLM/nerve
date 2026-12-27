//! `createId` of the contracts: a ULID after a prefix.

const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

pub(crate) fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis() as u64)
}

pub(crate) fn create_id(prefix: &str) -> String {
    let millis = now_ms();
    let mut random = [0u8; 16];
    // The system generator does not fail on supported platforms.
    aws_lc_rs::rand::fill(&mut random).expect("random bytes");
    let time = (0..10).rev().map(|digit| (millis >> (digit * 5)) as usize);
    let tail = random.iter().map(|byte| usize::from(*byte));
    let mut id = format!("{prefix}_");
    id.extend(
        time.chain(tail)
            .map(|value| char::from(ALPHABET[value % 32])),
    );
    id
}
