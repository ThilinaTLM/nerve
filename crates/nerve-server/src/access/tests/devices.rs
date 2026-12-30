use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};

use super::*;

struct Fixture {
    dir: tempfile::TempDir,
    now: Arc<AtomicI64>,
}

impl Fixture {
    fn new() -> Self {
        Fixture {
            dir: tempfile::tempdir().unwrap(),
            now: Arc::new(AtomicI64::new(1_000_000)),
        }
    }

    async fn store(&self) -> DeviceStore {
        let now = self.now.clone();
        let clock: Clock = Arc::new(move || now.load(Ordering::SeqCst));
        DeviceStore::open(self.dir.path().join("devices.json"), clock)
            .await
            .unwrap()
    }

    fn advance(&self, ms: i64) {
        self.now.fetch_add(ms, Ordering::SeqCst);
    }
}

fn phone() -> NewDevice<'static> {
    NewDevice {
        name: "Phone",
        kind: DeviceKind::Mobile,
        method: DeviceMethod::Pairing,
        ip: Some("10.0.0.2"),
        user_agent: None,
        iroh_key: None,
    }
}

async fn check(store: &DeviceStore, credential: &str) -> Verdict {
    store
        .authenticate(credential, None, None, None, true)
        .await
        .unwrap()
}

#[tokio::test]
async fn keeps_only_hashes_and_survives_a_restart() {
    let fixture = Fixture::new();
    let (device, credential) = fixture.store().await.create(phone()).await.unwrap();
    let text = std::fs::read_to_string(fixture.dir.path().join("devices.json")).unwrap();
    let secret = credential.split_once('.').unwrap().1;
    assert!(!text.contains(secret));
    assert!(text.contains("\"secretIssuedAt\": 1000000"), "{text}");

    let reopened = fixture.store().await;
    assert!(matches!(
        check(&reopened, &credential).await,
        Verdict::Ok { rotated: None, .. }
    ));
    let wrong = format!("nd_{}.{}", device.id, "x".repeat(43));
    assert_eq!(check(&reopened, &wrong).await, Verdict::Unknown);
    assert_eq!(check(&reopened, "nd_nonsense").await, Verdict::Malformed);
}

#[tokio::test]
async fn rotates_a_day_old_secret_and_accepts_the_old_one_for_a_minute() {
    let fixture = Fixture::new();
    let store = fixture.store().await;
    let (_, old) = store.create(phone()).await.unwrap();
    fixture.advance(DAY_MS + 1);
    let Verdict::Ok {
        rotated: Some(new), ..
    } = check(&store, &old).await
    else {
        panic!("expected a rotation");
    };
    assert!(matches!(
        check(&store, &old).await,
        Verdict::Ok { rotated: None, .. }
    ));
    assert!(matches!(
        check(&store, &new).await,
        Verdict::Ok { rotated: None, .. }
    ));
    fixture.advance(PREVIOUS_GRACE_MS + 1);
    assert_eq!(check(&store, &old).await, Verdict::Unknown);
}

#[tokio::test]
async fn an_idle_or_old_device_is_expired_but_still_listed() {
    let fixture = Fixture::new();
    let store = fixture.store().await;
    let (_, credential) = store.create(phone()).await.unwrap();
    fixture.advance(IDLE_LIFETIME_MS);
    assert_eq!(check(&store, &credential).await, Verdict::Expired);
    assert_eq!(store.list(None)[0].status, DeviceViewStatus::Expired);
    assert_eq!(store.active_count(), 0);
}

#[tokio::test]
async fn revoking_removes_every_device_but_the_kept_one() {
    let fixture = Fixture::new();
    let store = fixture.store().await;
    let (kept, _) = store.create(phone()).await.unwrap();
    let (other, credential) = store.create(phone()).await.unwrap();
    let removed = store.revoke_all(Some(&kept.id)).await.unwrap();
    assert_eq!(removed, [other]);
    assert_eq!(check(&store, &credential).await, Verdict::Unknown);
    assert_eq!(fixture.store().await.list(None).len(), 1);
}

#[tokio::test]
async fn a_damaged_file_revokes_everything() {
    let fixture = Fixture::new();
    std::fs::write(fixture.dir.path().join("devices.json"), "{not json").unwrap();
    assert!(fixture.store().await.list(None).is_empty());
}

#[tokio::test]
async fn ends_a_device_180_days_after_pairing_however_active() {
    let fixture = Fixture::new();
    let store = fixture.store().await;
    let (device, mut credential) = store.create(phone()).await.unwrap();
    assert_eq!(
        device.expires_at - device.created_at,
        ABSOLUTE_LIFETIME_MS as f64
    );
    for day in (20..180).step_by(20) {
        fixture.advance(20 * DAY_MS);
        match check(&store, &credential).await {
            Verdict::Ok {
                rotated: Some(new), ..
            } => credential = new,
            Verdict::Ok { .. } => {}
            other => panic!("day {day}: {other:?}"),
        }
    }
    fixture.advance(20 * DAY_MS);
    assert_eq!(check(&store, &credential).await, Verdict::Expired);
    assert_eq!(store.list(None)[0].status, DeviceViewStatus::Expired);
}

#[tokio::test]
async fn the_idle_limit_counts_from_the_last_use() {
    let fixture = Fixture::new();
    let store = fixture.store().await;
    let (_, credential) = store.create(phone()).await.unwrap();
    fixture.advance(IDLE_LIFETIME_MS - 1);
    let Verdict::Ok { rotated, .. } = check(&store, &credential).await else {
        panic!("expected the device to be active");
    };
    fixture.advance(IDLE_LIFETIME_MS);
    let current = rotated.unwrap_or(credential);
    assert_eq!(check(&store, &current).await, Verdict::Expired);
}

#[tokio::test]
async fn revokes_one_device() {
    let fixture = Fixture::new();
    let store = fixture.store().await;
    let (device, credential) = store.create(phone()).await.unwrap();
    assert!(store.revoke(&device.id).await.unwrap().is_some());
    assert_eq!(check(&store, &credential).await, Verdict::Unknown);
    assert_eq!(store.active_count(), 0);
}

#[tokio::test]
async fn push_subscriptions_stay_off_views_and_leave_with_the_device() {
    let fixture = Fixture::new();
    let store = fixture.store().await;
    let (a, _) = store.create(phone()).await.unwrap();
    let (b, _) = store.create(phone()).await.unwrap();
    let subscription: PushSubscription = serde_json::from_value(serde_json::json!({
        "endpoint": "https://push.example/abc",
        "keys": { "p256dh": "p", "auth": "a" },
    }))
    .unwrap();
    let set = store.set_push_subscription(&a.id, Some(subscription.clone()));
    assert!(set.await.unwrap());
    let missing = store.set_push_subscription("dev_missing", Some(subscription.clone()));
    assert!(!missing.await.unwrap());
    let views = serde_json::to_string(&store.list(None)).unwrap();
    assert!(!views.contains("push.example"));
    let reopened = fixture.store().await;
    assert_eq!(
        reopened.push_subscription(&a.id),
        Some(subscription.clone())
    );
    assert_eq!(reopened.subscribed().len(), 1);
    let path = fixture.dir.path().join("devices.json");
    let text = || std::fs::read_to_string(&path).unwrap();
    assert!(text().contains("push.example"));

    store.set_push_subscription(&a.id, None).await.unwrap();
    assert_eq!(store.push_subscription(&a.id), None);
    let again = store.set_push_subscription(&b.id, Some(subscription));
    again.await.unwrap();
    store.revoke(&b.id).await.unwrap();
    assert!(store.subscribed().is_empty());
    assert!(!text().contains("push.example"));
}

#[cfg(unix)]
#[tokio::test]
async fn the_file_is_private() {
    use std::os::unix::fs::PermissionsExt;
    let fixture = Fixture::new();
    fixture.store().await.create(phone()).await.unwrap();
    let metadata = std::fs::metadata(fixture.dir.path().join("devices.json")).unwrap();
    assert_eq!(metadata.permissions().mode() & 0o777, 0o600);
}

/// A stolen credential is useless without the key of the app it was made for.
#[tokio::test]
async fn an_iroh_credential_works_with_its_own_key_only() {
    let fixture = Fixture::new();
    let store = fixture.store().await;
    let app = NewDevice {
        iroh_key: Some("app"),
        ..phone()
    };
    let (device, credential) = store.create(app).await.unwrap();
    let (_, other) = store.create(phone()).await.unwrap();
    let store = fixture.store().await;
    for (credential, key, accepted) in [
        (&credential, Some("app"), true),
        (&credential, Some("stranger"), false),
        (&credential, None, false),
        (&other, Some("app"), false),
        (&other, None, true),
    ] {
        let verdict = store.authenticate(credential, None, None, key, true).await;
        assert_eq!(matches!(verdict, Ok(Verdict::Ok { .. })), accepted);
    }
    assert!(store.knows_iroh_key("app") && !store.knows_iroh_key("stranger"));
    store.revoke(&device.id).await.unwrap();
    assert!(!store.knows_iroh_key("app"));
}
