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
    }
}

async fn check(store: &DeviceStore, credential: &str) -> Verdict {
    store
        .authenticate(credential, None, None, true)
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
