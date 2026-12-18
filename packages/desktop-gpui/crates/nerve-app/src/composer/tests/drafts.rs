use super::*;

#[test]
fn empty_text_forgets_and_the_oldest_drafts_go_first() {
    let mut drafts = Drafts::new();
    for i in 0..MAX_DRAFTS as i64 + 2 {
        put(&mut drafts, format!("k{i}"), "text", i);
    }
    assert_eq!(drafts.len(), MAX_DRAFTS);
    assert!(!drafts.contains_key("k0") && !drafts.contains_key("k1"));
    put(&mut drafts, "k5".into(), "  ", 100);
    assert!(!drafts.contains_key("k5"));
}
