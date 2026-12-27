//! `createId` of the contracts: a prefix and a ULID.

use crate::access::{clock, random};

pub fn create(prefix: &str) -> String {
    const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
    let millis = clock::system()() as u64;
    let tail = random::bytes::<16>().unwrap_or_default();
    let time = (0..10).rev().map(|digit| (millis >> (digit * 5)) as usize);
    let mut id = format!("{prefix}_");
    id.extend(
        time.chain(tail.into_iter().map(usize::from))
            .map(|value| char::from(ALPHABET[value % 32])),
    );
    id
}
