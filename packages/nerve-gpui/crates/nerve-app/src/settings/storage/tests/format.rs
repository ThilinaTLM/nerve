use serde_json::json;

use super::*;

fn category(key: &str, bytes: u64) -> StorageCategoryUsage {
    serde_json::from_value(json!({
        "key": key, "label": key, "description": "", "bytes": bytes,
        "fileCount": 1, "cleanable": false, "protected": false,
    }))
    .unwrap()
}

fn keys(list: &[StorageCategoryUsage]) -> Vec<String> {
    list.iter().map(|c| c.key.to_string()).collect()
}

#[test]
fn the_four_largest_lead_and_sub_percent_categories_fold_away() {
    let (major, minor) = breakdown(
        &[
            category("logs", 160),
            category("cache", 5),
            category("payloads", 460),
            category("migrations", 0),
            category("database", 340),
            category("images", 20),
            category("plans", 4),
            category("other", 11),
        ],
        1000,
    );
    assert_eq!(
        keys(&major),
        ["payloads", "database", "logs", "images", "other"]
    );
    assert_eq!(keys(&minor), ["cache", "plans"]);
}

#[test]
fn coloured_categories_stay_even_when_tiny() {
    let (major, minor) = breakdown(
        &[category("database", 1_000_000), category("cache", 1)],
        1_000_001,
    );
    assert_eq!((major.len(), minor.len()), (2, 0));
}

#[test]
fn sizes_and_shares_read_like_the_web() {
    assert_eq!(percent_label(1, 1000), "<1%");
    assert_eq!(percent_label(0, 1000), "0%");
    assert_eq!(percent_label(460, 1000), "46%");
    assert_eq!(format_bytes(0), "0 B");
    assert_eq!(format_bytes(1023), "1023 B");
    assert_eq!(format_bytes(1536), "1.5 KB");
    assert_eq!(format_bytes(150 * 1024 * 1024), "150 MB");
}
