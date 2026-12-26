//! An installed extension's bundle run end to end: the reference's `account-test.test.ts` and
//! the direct-tool cases of `direct-tools-view.test.ts` and `extension-api.test.ts`.

use super::*;
use crate::host::{
    AccountSelection, Application, ApplyInput, CredentialState, ExtensionAccounts, ExtensionError,
    run_tool,
};
use crate::quick::{HostErrorCode, NestedAuthorizer, NestedRequest, SdkError};
use crate::runtime::WebServices;
use async_trait::async_trait;
use nerve_contracts::AccountKind;
use nerve_net::{NetworkSettings, UrlGuard};
use nerve_tools::compat_js::{CompatBundle, HtmlHost, PolicyHost};
use nerve_tools::exec::FileQueue;
use serde_json::json;
use std::path::Path;
use std::sync::Mutex;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

const BUNDLE: &str = r#"
const { ExtensionError } = globalThis.__nerveExtensionApi;
globalThis.__nerveExtension = {
  id: "probe", name: "Probe", description: "Test extension.", icon: "blocks",
  enabledByDefault: false,
  settings: { version: 1, fields: {
    account: { type: "account", kind: "probe", label: "Account" },
  } },
  accounts: { probe: {
    label: "Probe account",
    fields: { baseUrl: { type: "string", label: "Base URL", format: "url" } },
    secret: { label: "Token" },
    auth: { scheme: "bearer" },
    origins: ["{baseUrl}"],
    test: async (account, ctx) => {
      const selected = await ctx.accounts.selected("account");
      if (selected?.id !== account.id)
        return { ok: false, message: "The ctx is not bound to the account." };
      const path = String(account.fields.path ?? "/");
      if (path === "/incomplete")
        throw new ExtensionError("BAD_REQUEST", "Add the base URL first.");
      const response = await ctx.http.request({
        url: `${account.fields.baseUrl}${path}`,
        auth: { account: "account" },
      });
      return response.ok
        ? { ok: true }
        : { ok: false, message: `HTTP ${response.status}`, reason: "unreachable" };
    },
  } },
  permissions: { network: ["{account.baseUrl}"] },
  namespaces: [],
  tools: [{
    name: "probe_search", description: "Search.", risk: "external_read",
    parameters: { type: "object", properties: { query: { type: "string" } } },
    view: { sections: [{ id: "hits", type: "links" }, { id: "note", type: "text" }] },
    parse: (args) => args,
    authorize: () => ({ operation: "probe.search", targets: [], risk: "external_read" }),
    run: async (input) => {
      if (input.query === "missing") throw new ExtensionError("NOT_FOUND", "No such thing.");
      return [{ title: "One", url: "https://example.com/1", snippet: "first" }];
    },
    present: (output) => ({ text: "1 hit", sections: { hits: output, note: "done" } }),
  }],
};
"#;

fn probe() -> Arc<Extension> {
    let field = json!({ "type": "string", "label": "Base URL", "format": "url" });
    let data = json!({
        "id": "probe",
        "name": "Probe",
        "description": "Test extension.",
        "settings": { "fields": {
            "account": { "type": "account", "kind": "probe", "label": "Account" },
        } },
        "accounts": {
            "probe": {
                "label": "Probe account",
                "fields": { "baseUrl": field },
                "secret": { "label": "Token" },
                "auth": { "scheme": "bearer" },
                "origins": ["{baseUrl}"],
                "test": true,
            },
            "plain": { "label": "Plain account", "fields": {}, "secret": { "label": "Key" } },
        },
        "permissions": { "network": ["{account.baseUrl}"] },
        "tools": [{
            "name": "probe_search",
            "description": "Search.",
            "risk": "external_read",
            "parameters": { "type": "object", "properties": { "query": { "type": "string" } } },
            "view": { "sections": [
                { "id": "hits", "type": "links" },
                { "id": "note", "type": "text" },
            ] },
            "present": true,
        }],
    });
    let extension = Extension::from_data(&data.to_string(), "user", BUNDLE.into(), BTreeMap::new());
    Arc::new(extension.unwrap())
}

struct Accounts(String);

#[async_trait]
impl ExtensionAccounts for Accounts {
    async fn get(&self, kind: &str, id: &str, _: AccountSelection<'_>) -> Option<Value> {
        Some(json!({ "id": id, "name": "P", "kind": kind, "fields": { "baseUrl": self.0 } }))
    }
    async fn state(&self, _: &str, _: &str) -> CredentialState {
        CredentialState::Ready
    }
    async fn problem(&self, _: &str, _: &str) -> Option<String> {
        None
    }
    async fn apply(&self, _: &str, _: &str, _: ApplyInput) -> Result<Application, ExtensionError> {
        Ok(Application::Applied {
            headers: BTreeMap::from([("authorization".into(), "Bearer s3cret".into())]),
            query: BTreeMap::new(),
        })
    }
    async fn refresh_after_rejection(&self, _: &str, _: &str, _: i64) -> bool {
        false
    }
    fn platform_kinds(&self, _: &str) -> Vec<AccountKind> {
        Vec::new()
    }
}

struct NoHost;

#[async_trait]
impl ForeignHost for NoHost {
    async fn turn(&self, _: TurnScope<'_>) -> Result<ScopeServices, String> {
        Err("not used".into())
    }
    async fn call(&self, _: &HostCall, _: bool) -> Result<CallServices, String> {
        Err("not used".into())
    }
}

struct NoLibraries;

impl LibrarySources for NoLibraries {
    fn source(&self, file: &str) -> Result<String, String> {
        Err(format!("no library {file}"))
    }
}

fn engine() -> Engine {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../nerve-tools/assets");
    let bundle = CompatBundle::load(&assets).unwrap();
    Engine {
        catalog: Arc::new(Catalog::new(None).unwrap()),
        runtime: RuntimeServices {
            files: FileQueue::default(),
            libraries: PolicyHost::start(bundle.clone()).unwrap(),
            web: WebServices {
                guard: UrlGuard::default(),
                network: NetworkSettings::default(),
                html: HtmlHost::new(bundle),
                allow_private_network: true,
            },
        },
        libraries: Arc::new(NoLibraries),
        host: Arc::new(NoHost),
    }
}

fn ports(base: &str) -> HostPorts {
    HostPorts {
        settings: Arc::new(|_| serde_json::Map::new()),
        accounts: Arc::new(Accounts(base.to_owned())),
        models: None,
        store: None,
    }
}

/// `/refused` answers 401, `/slow-down` 429, anything else 200; records each authorization.
async fn serve() -> (String, Arc<Mutex<Vec<String>>>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            let mut buffer = [0u8; 8192];
            let read = socket.read(&mut buffer).await.unwrap_or(0);
            let head = String::from_utf8_lossy(&buffer[..read]).into_owned();
            let authorization = head.lines().find(|l| l.starts_with("authorization:"));
            log.lock()
                .unwrap()
                .push(authorization.unwrap_or_default().to_owned());
            let status = match head.split(' ').nth(1) {
                Some("/refused") => "401 Unauthorized",
                Some("/slow-down") => "429 Too Many Requests",
                _ => "200 OK",
            };
            let answer =
                format!("HTTP/1.1 {status}\r\ncontent-length: 0\r\nconnection: close\r\n\r\n");
            let _ = socket.write_all(answer.as_bytes()).await;
        }
    });
    (base, seen)
}

#[tokio::test]
async fn an_account_kind_is_tested_by_its_hook_with_the_injected_credential() {
    let (base, seen) = serve().await;
    let engine = engine();
    let extensions = [probe()];
    let test = async |kind: &str, path: &str| {
        let account = json!({
            "id": "p1", "name": "P", "kind": kind,
            "fields": { "baseUrl": base, "path": path },
        });
        engine
            .test_account(&extensions, kind, account, ports(&base))
            .await
    };
    let verified = test("probe", "/ok").await.ok().unwrap();
    assert_eq!(verified.status, "verified");
    assert_eq!(seen.lock().unwrap()[0], "authorization: Bearer s3cret");
    let refused = test("probe", "/refused").await.ok().unwrap();
    assert_eq!(refused.status, "rejected");
    let message = refused.message.unwrap_or_default();
    assert!(
        message.contains("Settings → Extensions → Probe"),
        "{message}"
    );
    let slow = test("probe", "/slow-down").await.ok().unwrap();
    assert_eq!(slow.status, "unreachable");
    assert_eq!(slow.message.as_deref(), Some("HTTP 429"));
    assert!(matches!(
        test("probe", "/incomplete").await,
        Err(AccountTestError::Incomplete(_))
    ));
    assert!(matches!(
        test("plain", "/ok").await,
        Err(AccountTestError::NotTestable(_))
    ));
}

#[derive(Default)]
struct Approvals(Mutex<Vec<String>>);

#[async_trait]
impl NestedAuthorizer for Approvals {
    async fn authorize(&self, request: NestedRequest) -> Result<(), SdkError> {
        if let NestedRequest::Operation { operation, .. } = request {
            self.0.lock().unwrap().push(operation);
        }
        Ok(())
    }
}

#[tokio::test]
async fn a_direct_tool_is_checked_fills_its_sections_and_keeps_error_codes() {
    let engine = engine();
    let extension = probe();
    let registry = engine.registry(None).await.unwrap();
    let silent: crate::host::Progress = Arc::new(|_, _| false);
    let session = ExtensionSession::new(
        ports("http://127.0.0.1:1"),
        engine.runtime.web.clone(),
        silent,
    );
    let env = RunEnv::new(
        RunHost {
            cwd: "/tmp".into(),
            conversation_dir: None,
            availability: BTreeMap::new(),
            ports: RunPorts {
                extension_host: Some(session.clone()),
                ..Default::default()
            },
        },
        registry.clone(),
        CancellationToken::new(),
    );
    let approvals = Arc::new(Approvals::default());
    let authorizer: Arc<dyn NestedAuthorizer> = approvals.clone();
    let run = async |query: &str| {
        let args = json!({ "query": query });
        run_tool(
            &extension,
            "probe_search",
            args,
            &env,
            &registry,
            &authorizer,
        )
        .await
    };
    let result = run("one").await.ok().unwrap();
    assert_eq!(result["content"], "1 hit");
    let details = &result["details"];
    assert_eq!(details["results"][0]["url"], "https://example.com/1");
    assert_eq!(details["sections"][0]["type"], "links");
    assert_eq!(details["sections"][1]["value"], "done");
    let error = run("missing").await.err().unwrap();
    assert_eq!(error.code, HostErrorCode::NotFound);
    assert_eq!(
        *approvals.0.lock().unwrap(),
        ["probe.search", "probe.search"]
    );
    session.dispose().await;
}
