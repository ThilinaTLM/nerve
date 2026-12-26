use super::*;

#[tokio::test]
async fn a_credential_change_moves_the_epoch_and_a_token_refresh_does_not() {
    let effects = Effects::default();
    let (sender, mut queued) = mpsc::unbounded_channel();
    effects.later.set(sender).unwrap();

    effects
        .credential_refreshed(CredentialOwner::Provider("p"))
        .await;
    assert_eq!(effects.credential_epoch(), 0);
    assert!(queued.try_recv().is_err());

    effects.account_changed("kind", "id").await;
    effects.provider_credentials_changed("p").await;
    assert_eq!(effects.credential_epoch(), 2);
    assert_eq!(queued.try_recv(), Ok(Later::RetryBlockedWork(None)));
}
