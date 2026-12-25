use super::*;
use crate::agent::testing::fixture;

#[tokio::test]
async fn a_scope_is_read_saved_and_a_stale_save_conflicts() {
    let f = fixture().await;
    let user = Target::User;
    let read = f.service.get_scope(&user).await.unwrap();
    assert_eq!(read["status"], "available", "{read}");
    let mutation = json!({
        "expectedRevision": read["source"]["revision"],
        "expectedDigest": read["source"]["digest"],
        "changes": {"reasoningLevel": "high"},
        "resets": [],
    });
    let saved = f.service.save_scope(&user, &mutation).await.unwrap();
    assert_eq!(saved["status"], "saved", "{saved}");
    let stale = f.service.save_scope(&user, &mutation).await.unwrap();
    assert_eq!(stale["status"], "conflict", "{stale}");
    let creation = f.service.get_creation(&user).await.unwrap();
    assert_eq!(creation["status"], "available", "{creation}");
}
