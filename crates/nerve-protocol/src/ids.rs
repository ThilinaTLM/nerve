//! Random ids of the transport. Stored entities use the sortable ids of
//! `nerve_contracts::ids` instead.

use uuid::Uuid;

/// `msg_<32 hex>`.
pub fn message_id() -> String {
    format!("msg_{}", Uuid::new_v4().simple())
}

/// `<prefix>_<uuid>`, for sessions, batches and subscriptions.
pub fn dashed_id(prefix: &str) -> String {
    format!("{prefix}_{}", Uuid::new_v4().hyphenated())
}

/// The time now as `Date.toISOString` writes it.
pub fn iso_now() -> String {
    let ms = web_time::SystemTime::now()
        .duration_since(web_time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis() as i64);
    nerve_compat::date::to_iso_string(ms).unwrap_or_default()
}
