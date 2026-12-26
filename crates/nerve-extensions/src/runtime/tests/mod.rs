//! The reference's `files.test.ts`, `file-edits.test.ts` and `web-methods.test.ts`.

use super::*;
use crate::quick::{
    Executor, LibrarySources, NestedAuthorizer, NestedRequest, Registry, RunHost, ScriptArguments,
    ScriptInput, ScriptResult,
};
use nerve_tools::compat_js::CompatBundle;
use serde_json::json;
use std::collections::BTreeMap;
use std::sync::Mutex;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio_util::sync::CancellationToken;

#[derive(Default)]
struct Policy(Mutex<Vec<String>>);

#[async_trait]
impl NestedAuthorizer for Policy {
    async fn authorize(&self, request: NestedRequest) -> Result<(), SdkError> {
        if let NestedRequest::Tool { tool_name, .. } = request {
            self.0.lock().unwrap().push(tool_name);
        }
        Ok(())
    }
}

struct NoLibraries;

impl LibrarySources for NoLibraries {
    fn source(&self, file: &str) -> Result<String, String> {
        Err(format!("no library {file}"))
    }
}

fn executor(allow_private_network: bool) -> Executor {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../nerve-tools/assets");
    let bundle = CompatBundle::load(&assets).unwrap();
    let handler = handlers(RuntimeServices {
        files: FileQueue::default(),
        libraries: PolicyHost::start(bundle.clone()).unwrap(),
        web: WebServices {
            guard: UrlGuard::default(),
            network: NetworkSettings::default(),
            html: HtmlHost::new(bundle),
            allow_private_network,
        },
    });
    Executor {
        registry: Arc::new(Registry::new(handler, Vec::new(), BTreeMap::new()).unwrap()),
        libraries: Arc::new(NoLibraries),
    }
}

struct Project {
    root: tempfile::TempDir,
    policy: Arc<Policy>,
    ports: ports::RunPorts,
}

impl Project {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(root.path().join("work")).unwrap();
        Self {
            root,
            policy: Arc::default(),
            ports: Default::default(),
        }
    }

    fn path(&self, name: &str) -> std::path::PathBuf {
        self.root.path().join("work").join(name)
    }

    fn put(&self, name: &str, content: &str) {
        std::fs::create_dir_all(self.path(name).parent().unwrap()).unwrap();
        std::fs::write(self.path(name), content).unwrap();
    }

    fn get(&self, name: &str) -> String {
        std::fs::read_to_string(self.path(name)).unwrap()
    }

    fn authorized(&self) -> Vec<String> {
        std::mem::take(&mut *self.policy.0.lock().unwrap())
    }

    async fn run_on(&self, executor: &Executor, code: &str) -> ScriptResult {
        // Only so many scripts run at once in one process, and tests run in parallel.
        loop {
            let run = executor.run(ScriptInput {
                arguments: ScriptArguments {
                    code: code.to_string(),
                    timeout_seconds: None,
                },
                host: RunHost {
                    cwd: self.root.path().join("work"),
                    conversation_dir: Some(self.root.path().join("conversation")),
                    availability: BTreeMap::new(),
                    ports: self.ports.clone(),
                },
                authorizer: self.policy.clone(),
                live: Box::new(|_| {}),
                cancel: CancellationToken::new(),
            });
            match run.await {
                Ok(result) => return result,
                Err(error) if error.0.contains("already running") => {
                    tokio::time::sleep(std::time::Duration::from_millis(20)).await;
                }
                Err(error) => panic!("{}", error.0),
            }
        }
    }

    async fn run(&self, code: &str) -> Vec<String> {
        let result = self.run_on(&executor(true), code).await;
        result.content.split('\n').map(str::to_string).collect()
    }
}

async fn listing_and_searching() {
    let project = Project::new();
    project.put("src/a.ts", "const needle = 1;\n");
    project.put("src/deep/b.ts", "needle();\n");
    let lines = project
        .run(
            r#"console.log(JSON.stringify(await files.list("src/**/*.ts")));
console.log(JSON.stringify(await files.search({ pattern: "needle", glob: "*.ts" })));
console.log(JSON.stringify(await files.list({ glob: "*.ts", limit: 1 })));"#,
        )
        .await;
    assert_eq!(lines[0], r#"["src/a.ts","src/deep/b.ts"]"#);
    assert!(lines[1].contains(r#"{"path":"src/a.ts","line":1,"text":"const needle = 1;"}"#));
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("files.list: showing the first 1 of 2;")),
        "{lines:?}"
    );
    assert_eq!(project.authorized(), ["find", "grep", "find"]);
}

async fn editing() {
    let project = Project::new();
    project.put("src/a.ts", "getUser(1);\r\ngetUser(2);\r\n");
    project.put("src/c.ts", "unrelated\n");
    let lines = project
        .run(
            r#"const result = await files.edit({ edits: [
  { glob: "src/*.ts", pattern: /getUser\((\d)\)/g, replacement: "loadUser($1)" },
] });
console.log(result.diff.split("\n")[0]);
try {
  await files.edit({ edits: [
    { path: "src/a.ts", oldText: "loadUser(1)", newText: "x" },
    { path: "src/c.ts", oldText: "missing", newText: "y" },
  ] });
} catch (e) { console.log(e.message) }
const dry = await files.edit({ dryRun: true, edits: [{ path: "src/c.ts", pattern: /un(\w+)/, replacement: "$1" }] });
console.log(JSON.stringify([dry.files[0].added, dry.files[0].removed]));
await files.write({ path: "src/new.ts", data: "made" });
console.log(await files.read("src/new.ts"));
try { await files.edit({ edits: [{ oldText: "a", newText: "b" }] }) } catch (e) { console.log(e.message.split(" Declaration:")[0]) }
try { await files.edit({ glob: "*.nope", edits: [{ oldText: "a", newText: "b" }] }) } catch (e) { console.log(`${e.code}: ${e.message}`) }"#,
        )
        .await;
    assert_eq!(lines[0], "--- src/a.ts");
    assert_eq!(
        lines[1],
        "edits[1].oldText was not found in src/c.ts. Reread the file and use exact current text."
    );
    assert_eq!(lines[2], "[1,1]");
    assert_eq!(lines[3], "made");
    assert_eq!(
        lines[4],
        "edits[0] needs a path or glob, on the edit or on the call."
    );
    assert_eq!(lines[5], r#"NOT_FOUND: glob "*.nope" matches no files."#);
    assert!(
        lines.iter().any(|l| l == "Created: file src/new.ts"),
        "{lines:?}"
    );
    assert!(lines.iter().any(|l| l == "Updated: file src/a.ts"));
    assert_eq!(project.get("src/a.ts"), "loadUser(1);\r\nloadUser(2);\r\n");
    assert_eq!(project.get("src/c.ts"), "unrelated\n");
}

async fn transforming_and_long_diffs() {
    let project = Project::new();
    project.put("src/a.ts", "one(1);\r\n");
    project.put("src/b.ts", "one(2);\n");
    project.put("big.txt", &"line\n".repeat(2000));
    let lines = project
        .run(
            r#"await files.edit({ glob: "src/*.ts", transform: (t) => t.replace("one", "two") });
const result = await files.edit({ edits: [{ path: "big.txt", pattern: "line", replacement: "row", all: true }] });
console.log(result.diffFile, result.diff.endsWith("[diff truncated; full diff: artifact:edit-1.diff]"));"#,
        )
        .await;
    assert!(
        lines.iter().any(|l| l == "artifact:edit-1.diff true"),
        "{lines:?}"
    );
    assert!(lines.iter().any(|l| l == "Transform: 2 files changed"));
    assert_eq!(project.get("src/a.ts"), "two(1);\r\n");
    assert_eq!(project.get("src/b.ts"), "two(2);\n");
    assert!(
        project
            .root
            .path()
            .join("conversation/quick-script/edit-1.diff")
            .is_file()
    );
}

async fn artifacts() {
    let project = Project::new();
    let lines = project
        .run(
            r##"console.log(await artifacts.write({ name: "a.txt", data: "héllo" }), await artifacts.write({ name: "artifact:résumé 日本.md", data: "two" }));
console.log(await artifacts.read("a.txt"));
try { await artifacts.write({ name: "sub/x.txt", data: "" }) } catch (e) { console.log(e.message) }
try { await artifacts.read("missing.md") } catch (e) { console.log(`${e.code}: ${e.message}`) }
await artifacts.edit({ name: "a.txt", edits: [{ oldText: "héllo", newText: "1 two" }, { oldText: "1 two", newText: "x" }] });
console.log(await artifacts.read("a.txt"), (await artifacts.list()).length);
try { await files.read("artifact:a.txt") } catch (e) { console.log(e.message) }"##,
        )
        .await;
    assert_eq!(lines[0], "artifact:a.txt artifact:résumé 日本.md");
    assert_eq!(lines[1], "héllo");
    assert!(
        lines[2].contains("For a workspace file use files.* instead"),
        "{lines:?}"
    );
    assert!(
        lines[3].starts_with(
            r#"NOT_FOUND: artifact "missing.md" not found; artifacts.list() shows: a.txt, "#
        ),
        "{lines:?}"
    );
    assert_eq!(lines[4], "x 2");
    assert!(lines[5].starts_with("artifact:a.txt is an artifact; use artifacts.*"));
    assert!(project.authorized().is_empty());
}

async fn images() {
    let project = Project::new();
    // A 2×1 PNG.
    let png = nerve_compat::base64::decode(
        "iVBORw0KGgoAAAANSUhEUgAAAAIAAAABCAYAAAD0In+KAAAADklEQVR4nGP4z8AAQv8BD/kD/YURmXYAAAAASUVORK5CYII=",
    );
    std::fs::write(project.path("p.png"), &png).unwrap();
    let lines = project
        .run(
            r#"console.log((await image("p.png").info()).width);
console.log(await image("p.png").resize({ width: 1 }).save("small"));"#,
        )
        .await;
    assert_eq!(lines[0], "2", "{lines:?}");
    assert_eq!(lines[1], "artifact:small.png", "{lines:?}");
    assert_eq!(project.authorized(), ["read", "read"]);
}

async fn serve() -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let mut request = [0; 2048];
            let read = stream.read(&mut request).await.unwrap_or(0);
            let request = String::from_utf8_lossy(&request[..read]);
            let (status, kind, body) = match request.split(' ').nth(1) {
                Some("/page") => (200, "text/html", "<title>A &amp; B</title><h1>Hello</h1>"),
                Some("/data") => (200, "application/json", r#"{"a":[1,2]}"#),
                Some("/file") => (200, "image/png", "PNG"),
                _ => (404, "application/octet-stream", "gone"),
            };
            let response = format!(
                "HTTP/1.1 {status} X\r\ncontent-type: {kind}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = stream.write_all(response.as_bytes()).await;
        }
    });
    origin
}

struct Servers;

#[async_trait]
impl ports::McpAgent for Servers {
    async fn list_servers(&self) -> Result<Vec<Value>, SdkError> {
        Ok(vec![
            json!({ "name": "gh", "state": "idle", "scope": "user" }),
            json!({ "name": "off", "state": "needs_review", "scope": "project" }),
        ])
    }
    async fn list_tools(&self, _: &str, _: &CancellationToken) -> Result<Vec<Value>, SdkError> {
        Ok(vec![
            json!({ "server": "gh", "name": "create_issue", "inputSchema": {} }),
        ])
    }
    async fn call_tool(
        &self,
        _: &str,
        tool: &str,
        _: Map<String, Value>,
        _: &CancellationToken,
    ) -> Result<Value, SdkError> {
        Ok(json!({
            "content": [
                { "type": "text", "text": "done" },
                { "type": "image", "data": "UE5H", "mimeType": "image/png" },
            ],
            "isError": tool == "fail",
        }))
    }
    async fn list_resources(&self, _: &str, _: &CancellationToken) -> Result<Vec<Value>, SdkError> {
        Ok(Vec::new())
    }
    async fn read_resource(
        &self,
        _: &str,
        _: &str,
        _: &CancellationToken,
    ) -> Result<Vec<Value>, SdkError> {
        Ok(Vec::new())
    }
}

async fn servers() {
    let mut project = Project::new();
    project.ports.mcp = Some(Arc::new(Servers));
    let lines = project
        .run(
            r#"console.log((await mcp.tools.search("issue")).map((t) => t.name).join());
const result = await mcp.tools.call({ server: "gh", tool: "create_issue" });
console.log(result.text, result.files[0]);
try { await mcp.tools.call({ server: "gh", tool: "fail" }) } catch (e) { console.log(`${e.code}: ${e.message}`) }
try { await mcp.tools.get({ server: "gh", tool: "nope" }) } catch (e) { console.log(`${e.code}: ${e.message}`) }
try { await configuration.list({ kind: "extensions" }) } catch (e) { console.log(e.message.includes('"extension"')) }
try { await launches.list() } catch (e) { console.log(`${e.code}: ${e.message}`) }"#,
        )
        .await;
    assert_eq!(
        lines[..6],
        [
            "create_issue",
            "done artifact:mcp-gh-create_issue-1.png",
            "SERVER_ERROR: MCP tool gh/fail reported an error: done",
            r#"NOT_FOUND: MCP server "gh" has no tool "nope". Its tools: create_issue."#,
            "true",
            "FORBIDDEN: no access to launches",
        ],
        "{lines:?}"
    );
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("MCP servers not used: off (needs_review).")),
        "{lines:?}"
    );
}

async fn fetching() {
    let project = Project::new();
    let origin = serve().await;
    let code = format!(
        r##"const page = await web.fetch("{origin}/page");
console.log(page.title, page.status, page.content.includes("# Hello"));
console.log(JSON.stringify((await web.fetch("{origin}/data")).content));
try {{ await web.fetch({{ url: "{origin}/page", as: "json" }}) }} catch (e) {{ console.log(e.message.includes("did not return valid JSON")) }}
console.log(await web.fetch("{origin}/file"));
const gone = await web.fetch("{origin}/gone");
console.log(gone.status, gone.content);"##
    );
    let lines = project.run(&code).await;
    assert_eq!(
        lines[..5],
        [
            "A & B 200 true",
            r#"{"a":[1,2]}"#,
            "true",
            "artifact:web-1.png",
            "404 gone"
        ],
        "{lines:?}"
    );
    assert_eq!(project.authorized()[0], "web_fetch");
    let blocked = project
        .run_on(
            &executor(false),
            &format!(
                r#"try {{ await web.fetch("{origin}/page") }} catch (e) {{ console.log(e.code) }}"#
            ),
        )
        .await;
    assert!(blocked.content.starts_with("BAD_REQUEST"));
}

#[test]
fn a_title_is_decoded_once() {
    assert_eq!(
        web::html_title("<TITLE a>\n &amp;lt;x&#39; </title>").as_deref(),
        Some("&lt;x'")
    );
}

// One test, because scripts share the process-wide slots.
#[tokio::test(flavor = "multi_thread")]
async fn methods_do_what_the_reference_does() {
    listing_and_searching().await;
    editing().await;
    transforming_and_long_diffs().await;
    artifacts().await;
    images().await;
    fetching().await;
    servers().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 8)]
async fn writes_started_together_land_in_the_order_they_were_made() {
    let executor = executor(false);
    let project = Project::new();
    let code = r#"
        files.write({ path: "a.txt", data: "one" });
        files.write({ path: "a.txt", data: "two" });
        await files.write({ path: "a.txt", data: "three" });
    "#;
    for _ in 0..30 {
        let result = project.run_on(&executor, code).await;
        assert_eq!(project.get("a.txt"), "three", "{result:?}");
    }
}
