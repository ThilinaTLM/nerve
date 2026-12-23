//! The web's `storage-format.ts`: sizes, shares and the breakdown order.

use nerve_client::contracts::{StorageCategoryKey, StorageCategoryUsage, StorageCleanupTarget};

pub fn format_bytes(bytes: u64) -> String {
    if bytes == 0 {
        return "0 B".into();
    }
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let exponent = ((bytes.ilog2() / 10) as usize).min(UNITS.len() - 1);
    let value = bytes as f64 / 1024f64.powi(exponent as i32);
    let decimals = usize::from(value < 100. && exponent != 0);
    format!("{value:.decimals$} {}", UNITS[exponent])
}

/// "46%", or "<1%" for a share that rounds to nothing.
pub fn percent_label(bytes: u64, total: u64) -> String {
    let percent = if total > 0 {
        ((bytes as f64 / total as f64) * 100.).round().min(100.) as u64
    } else {
        0
    };
    if percent == 0 && bytes > 0 {
        "<1%".into()
    } else {
        format!("{percent}%")
    }
}

/// How many of the largest categories get their own colour.
pub const COLOURED: usize = 4;

/// Non-empty categories, largest first: `major` are the coloured ones and
/// those of at least 1% of the total, `minor` the rest. A category's place in
/// `major` then `minor` picks its colour.
pub fn breakdown(
    categories: &[StorageCategoryUsage],
    total: u64,
) -> (Vec<StorageCategoryUsage>, Vec<StorageCategoryUsage>) {
    let mut sorted: Vec<_> = categories.iter().filter(|c| c.bytes > 0).collect();
    sorted.sort_by_key(|c| std::cmp::Reverse(c.bytes));
    let (major, minor): (Vec<_>, Vec<_>) = sorted
        .into_iter()
        .enumerate()
        .partition(|(ix, c)| *ix < COLOURED || c.bytes as f64 >= total as f64 * 0.01);
    let take = |list: Vec<(usize, &StorageCategoryUsage)>| {
        list.into_iter().map(|(_, c)| c.clone()).collect()
    };
    (take(major), take(minor))
}

/// The cleanup choice that frees a category's space, if one does.
pub fn cleanup_target(key: StorageCategoryKey) -> Option<StorageCleanupTarget> {
    use StorageCategoryKey as Key;
    Some(match key {
        Key::Payloads => StorageCleanupTarget::Conversations,
        Key::Logs => StorageCleanupTarget::DatedLogs,
        Key::CrashReports => StorageCleanupTarget::CrashReports,
        Key::Cache => StorageCleanupTarget::Cache,
        Key::TemporaryFiles => StorageCleanupTarget::Tmp,
        _ => return None,
    })
}

#[cfg(test)]
#[path = "tests/format.rs"]
mod tests;
