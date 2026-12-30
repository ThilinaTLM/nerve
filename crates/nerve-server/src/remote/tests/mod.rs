use nerve_storage::paths::HomePaths;

use super::*;

#[derive(Default)]
struct Notices(StdMutex<Vec<Value>>);

impl NoticeSink for Notices {
    fn publish(&self, event_type: &str, data: Value) {
        assert_eq!(event_type, "access.remote_changed");
        self.0.lock().unwrap().push(data["remoteAccess"].clone());
    }
    fn publish_to(&self, _: &[String], _: &str, _: Value) {}
}

struct Fake {
    method: RemoteAccessMethod,
    board: Arc<Board>,
    calls: Arc<StdMutex<Vec<String>>>,
}

#[async_trait]
impl Transport for Fake {
    fn method(&self) -> RemoteAccessMethod {
        self.method
    }
    async fn apply(&self, on: bool) {
        let (method, state) = (self.method.as_str(), if on { "on" } else { "off" });
        self.calls.lock().unwrap().push(format!("{method} {state}"));
        let address = method.to_owned();
        self.board.report(
            self.method,
            if on {
                RemoteAccessState::Ready { address }
            } else {
                RemoteAccessState::Off
            },
        );
    }
    async fn close(&self) {}
}

/// Two ways in at once would leave one open that the page does not show.
#[tokio::test]
async fn only_the_chosen_method_runs_and_is_reported() {
    let dir = tempfile::tempdir().unwrap();
    let settings = HomeSettings::new(HomePaths::new(dir.path()));
    settings.load(true).await.unwrap();
    let notices = Arc::new(Notices::default());
    let board = Arc::new(Board::new(notices.clone()));
    let calls = Arc::new(StdMutex::new(Vec::new()));
    let transports = [RemoteAccessMethod::Lan, RemoteAccessMethod::Iroh].map(|method| {
        let (board, calls) = (board.clone(), calls.clone());
        Arc::new(Fake {
            method,
            board,
            calls,
        }) as Arc<dyn Transport>
    });
    let remote = RemoteAccess::new(transports.into(), board, settings.clone());
    let save = async |change: Value| {
        let patch = json!({ "application": { "network": { "remoteAccess": change } } });
        settings.patch_settings(patch).await.unwrap();
        remote.apply().await;
        std::mem::take(&mut *calls.lock().unwrap())
    };

    remote.apply().await;
    assert_eq!(
        std::mem::take(&mut *calls.lock().unwrap()),
        ["iroh off", "lan off"]
    );
    assert_eq!(
        save(json!({ "enabled": true })).await,
        ["iroh off", "lan on"]
    );
    assert_eq!(
        save(json!({ "method": "iroh" })).await,
        ["lan off", "iroh on"]
    );
    assert_eq!(remote.status().method, RemoteAccessMethod::Iroh);
    // Off keeps the choice.
    assert_eq!(
        save(json!({ "enabled": false })).await,
        ["lan off", "iroh off"]
    );
    assert_eq!(remote.status(), off(RemoteAccessMethod::Iroh));

    let states: Vec<_> = std::mem::take(&mut *notices.0.lock().unwrap())
        .iter()
        .map(|notice| {
            format!("{} {}", notice["method"], notice["status"]["state"]).replace('"', "")
        })
        .collect();
    assert_eq!(
        states,
        ["lan ready", "lan off", "iroh off", "iroh ready", "iroh off"]
    );
}
