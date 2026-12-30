//! `nerve-server web`, what `npx @nervekit/web` runs: the Nerve server and the
//! browser client, without a desktop. `nerve-web-serve` hands out the client;
//! this starts it and, unless the home already has one, the server. Port of
//! `cli/web.ts` and `cli/web-daemon.ts`.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use anyhow::{Context, anyhow, bail};
use nerve_contracts::{PairingCodeCreateRequest, PeerDescriptor, PeerRole};
use nerve_storage::paths::resolve_home;
use serde_json::{Value, json};
use tokio::process::{Child, ChildStdin, Command as Process};
use tokio::signal::unix::{SignalKind, signal};
use tokio::time::{Instant, sleep, timeout};
use tokio_util::sync::CancellationToken;

use super::pair::{LocalServer, create_code, local_server};
use super::web_options::{
    Command, WebOptions, connect_link, page_tailscale_port, parse, recoverable_in_browser,
    tunnel_problem_text, usage,
};
use crate::lifecycle::VERSION;

const POLL: Duration = Duration::from_millis(250);
/// The first certificate of a tailnet name takes tens of seconds.
const TUNNEL_TIMEOUT: Duration = Duration::from_secs(120);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(5);
const STOP_TIMEOUT: Duration = Duration::from_secs(10);
const LINK_TTL_SECONDS: u64 = 300;

/// Runs the command and prints its own failure.
pub async fn run(args: &[String]) -> u8 {
    match execute(args).await {
        Ok(()) => 0,
        Err(error) => {
            eprintln!("[nerve] {error:#}");
            1
        }
    }
}

async fn execute(args: &[String]) -> anyhow::Result<()> {
    let options = parse(args)?;
    let home = match &options.home {
        Some(home) => resolve_home(Some(home.into())),
        None => resolve_home(std::env::var_os("NERVE_HOME")),
    };
    match options.command {
        Command::Help => print!("{}", usage()),
        Command::Version => println!("@nervekit/web {VERSION}"),
        Command::Pair => pair(&home, options.ttl_seconds).await?,
        Command::Serve => serve(&options, &home).await?,
    }
    Ok(())
}

fn client() -> anyhow::Result<reqwest::Client> {
    Ok(reqwest::Client::builder().no_proxy().build()?)
}

async fn get(server: &LocalServer, path: &str) -> anyhow::Result<Value> {
    let reply = client()?
        .get(format!("{}{path}", server.url))
        .bearer_auth(&server.token)
        .timeout(REQUEST_TIMEOUT)
        .send()
        .await?;
    if !reply.status().is_success() {
        bail!("{path} returned {}.", reply.status().as_u16());
    }
    Ok(serde_json::from_slice(&reply.bytes().await?)?)
}

/// The home's server, if one answers and accepts this home's token.
async fn running_server(home: &Path) -> Option<LocalServer> {
    let server = local_server(home)?;
    get(&server, "/api/health").await.ok()?;
    Some(server)
}

/// The state of private access through Tailscale; off when another method is chosen.
async fn tunnel_status(server: &LocalServer) -> anyhow::Result<Value> {
    let remote = &get(server, "/api/client-config").await?["status"]["remoteAccess"];
    Ok(if remote["method"] == "tailscale" {
        remote["status"].clone()
    } else {
        json!({ "state": "off" })
    })
}

async fn browser_code(server: &LocalServer, ttl: u64) -> anyhow::Result<String> {
    let request: PairingCodeCreateRequest =
        serde_json::from_value(json!({ "purpose": "browser", "ttlSeconds": ttl }))?;
    let code = serde_json::to_value(create_code(server, &request).await?)?;
    Ok(code["code"].as_str().unwrap_or_default().to_owned())
}

async fn pair(home: &Path, ttl: u64) -> anyhow::Result<()> {
    let Some(server) = running_server(home).await else {
        bail!(
            "No Nerve server is running for {}. Start it with: npx @nervekit/web@{VERSION}",
            home.display()
        );
    };
    // A server that could not open its storage pairs, but has no status.
    let tunnel = tunnel_status(&server).await.ok();
    let code = browser_code(&server, ttl).await?;
    let url = tunnel
        .as_ref()
        .filter(|tunnel| tunnel["state"] == "ready")
        .and_then(|tunnel| tunnel["address"].as_str());
    println!("Pairing code:  {code}  (works once, for {ttl} s)");
    println!("Nerve server:  {}", url.unwrap_or(&server.url));
    Ok(())
}

/// A systemd scope lets the server contain what agents start, as under the
/// desktop apps. Containers and some servers have no user systemd; the server
/// then runs without it.
async fn delegated_scope() -> bool {
    let overridden = std::env::var("NERVE_ALLOW_UNCONTAINED_PROCESSES").is_ok_and(|v| v == "1")
        || std::env::var_os("NERVE_CGROUP_ROOT").is_some_and(|root| !root.is_empty());
    if overridden {
        return false;
    }
    let probe = Process::new("systemd-run")
        .args(["--user", "--scope", "--quiet", "--collect", "true"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .status();
    matches!(timeout(REQUEST_TIMEOUT, probe).await, Ok(Ok(status)) if status.success())
}

/// Starts this program as the server.
async fn start_server(home: &Path) -> anyhow::Result<Child> {
    let program = std::env::current_exe()?;
    let scoped = delegated_scope().await;
    let mut command = if scoped {
        let mut command = Process::new("systemd-run");
        command
            .args(["--user", "--scope", "--quiet", "--collect"])
            // Under load, other apps get CPU time before what agents run (the default is 100).
            .args(["--property=Delegate=yes", "--property=CPUWeight=25", "--"])
            .arg(program)
            .env("NERVE_LINUX_DELEGATED_CGROUP", "1");
        command
    } else {
        Process::new(program)
    };
    command
        .env("NERVE_HOME", home)
        // The server stops when this process is gone, however it ended.
        .env("NERVE_SHUTDOWN_ON_STDIN_CLOSE", "1")
        .env_remove("NERVE_DAEMON_TOKEN")
        .stdin(Stdio::piped())
        .spawn()
        .context("cannot start the Nerve server")
}

/// Waits through start and storage upgrades. A failed upgrade that the page can
/// resolve comes back with its reason; any other failure is the error.
async fn server_ready(home: &Path) -> anyhow::Result<(LocalServer, Option<String>)> {
    let mut shown = String::new();
    loop {
        if let Some(server) = running_server(home).await {
            let lifecycle = get(&server, "/api/lifecycle").await.unwrap_or_default();
            let message = lifecycle["message"].as_str().unwrap_or_default();
            match lifecycle["state"].as_str() {
                Some("ready") => return Ok((server, None)),
                Some("failed") => {
                    let failure = &lifecycle["failure"];
                    // The message of a failed upgrade names its report.
                    let problem = format!(
                        "The Nerve server could not start: {}",
                        failure["message"].as_str().unwrap_or(message)
                    );
                    if recoverable_in_browser(failure) {
                        return Ok((server, Some(problem)));
                    }
                    bail!("{problem}");
                }
                Some("upgrading") if message != shown => {
                    shown = message.to_owned();
                    println!("[nerve] {shown}…");
                }
                _ => {}
            }
        }
        sleep(POLL).await;
    }
}

/// `settings.update` over protocol HTTP.
async fn save_tunnel_setting(server: &LocalServer) -> anyhow::Result<()> {
    let source = PeerDescriptor {
        role: PeerRole::Ui,
        id: Some("nerve-web".to_owned()),
        name: None,
        instance_id: Some("nerve-web".to_owned()),
    };
    let target: PeerDescriptor = serde_json::from_value(json!({ "role": "workbench_server" }))?;
    let data = json!({
        "method": "settings.update",
        "params": { "application": { "network": { "remoteAccess": { "enabled": true, "method": "tailscale" } } } },
    });
    let request = nerve_protocol::envelope::message("request", &data, &source, &target);
    let reply = client()?
        .post(format!("{}/api/protocol/v1", server.url))
        .bearer_auth(&server.token)
        .header("content-type", "application/vnd.nerve.protocol.v1+json")
        .body(nerve_compat::json::stringify(&request)?.into_bytes())
        .send()
        .await?;
    let status = reply.status();
    let body: Value = serde_json::from_slice(&reply.bytes().await?).unwrap_or_default();
    if body["kind"] != "response" {
        match body["data"]["message"].as_str() {
            Some(message) => bail!("{message}"),
            None => bail!("Request failed ({})", status.as_u16()),
        }
    }
    Ok(())
}

/// Turns on the saved private access setting; returns the tailnet address.
async fn enable_tunnel(server: &LocalServer) -> anyhow::Result<String> {
    let url = |status: &Value| status["address"].as_str().unwrap_or_default().to_owned();
    let status = tunnel_status(server).await?;
    if status["state"] == "ready" {
        return Ok(url(&status));
    }
    println!("[nerve] Turning on private access through Tailscale…");
    save_tunnel_setting(server).await?;
    let deadline = Instant::now() + TUNNEL_TIMEOUT;
    while Instant::now() < deadline {
        sleep(POLL).await;
        let status = tunnel_status(server).await?;
        match status["state"].as_str() {
            Some("ready") => return Ok(url(&status)),
            Some("problem") => bail!("{}", tunnel_problem_text(&status["problem"])),
            _ => {}
        }
    }
    bail!("Tailscale did not answer in time. Try again.")
}

fn web_serve_binary(options: &WebOptions) -> anyhow::Result<PathBuf> {
    let given = std::env::var_os("NERVE_WEB_SERVE")
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
        .or_else(|| options.web_serve.clone().map(PathBuf::from));
    if let Some(path) = given {
        return Ok(path);
    }
    let beside = std::env::current_exe()?.with_file_name("nerve-web-serve");
    if beside.is_file() {
        return Ok(beside);
    }
    Err(anyhow!(
        "nerve-web-serve is not installed; install @nervekit/web again."
    ))
}

/// The parts of the program; it ends when one of them does.
#[derive(Default)]
struct Children {
    server: Option<Child>,
    /// Held open: its end stops the server, and `Child::wait` closes a pipe it still owns.
    server_input: Option<ChildStdin>,
    page: Option<Child>,
}

async fn ended(child: &mut Option<Child>) -> String {
    let Some(child) = child else {
        return std::future::pending().await;
    };
    match child.wait().await {
        Ok(status) => {
            use std::os::unix::process::ExitStatusExt;
            match (status.signal(), status.code()) {
                (Some(signal), _) => format!("signal {signal}"),
                (None, code) => format!("exit code {}", code.unwrap_or_default()),
            }
        }
        Err(error) => error.to_string(),
    }
}

/// SIGTERM, then SIGKILL after ten seconds.
async fn end(child: Option<Child>) {
    let Some(mut child) = child else { return };
    let Some(pid) = child.id().and_then(|pid| libc::pid_t::try_from(pid).ok()) else {
        return;
    };
    // SAFETY: the pid is of a child that was not reaped yet.
    unsafe { libc::kill(pid, libc::SIGTERM) };
    if timeout(STOP_TIMEOUT, child.wait()).await.is_err() {
        let _ = child.kill().await;
    }
}

async fn serve(options: &WebOptions, home: &Path) -> anyhow::Result<()> {
    let binary = web_serve_binary(options)?;
    let stop = CancellationToken::new();
    let mut interrupt = signal(SignalKind::interrupt())?;
    let mut terminate = signal(SignalKind::terminate())?;
    // Under `nohup` a closed terminal must not stop the server.
    let hangup = (!crate::env::is_ignored(libc::SIGHUP))
        .then(|| signal(SignalKind::hangup()))
        .transpose()?;
    let stopping = stop.clone();
    tokio::spawn(async move {
        let hangup = async {
            match hangup {
                Some(mut hangup) => hangup.recv().await,
                None => std::future::pending().await,
            }
        };
        tokio::select! {
            _ = interrupt.recv() => {}
            _ = terminate.recv() => {}
            _ = hangup => {}
        }
        stopping.cancel();
    });

    let mut children = Children::default();
    let outcome = run_parts(options, home, &binary, &stop, &mut children).await;
    end(children.server.take()).await;
    end(children.page.take()).await;
    outcome
}

/// `work`, unless a stop is asked or a part of the program ends first.
async fn while_running<T>(
    stop: &CancellationToken,
    children: &mut Children,
    work: impl Future<Output = anyhow::Result<T>>,
) -> anyhow::Result<Option<T>> {
    let Children { server, page, .. } = children;
    tokio::select! {
        biased;
        () = stop.cancelled() => Ok(None),
        reason = ended(server) => Err(anyhow!("The Nerve server stopped ({reason}).")),
        reason = ended(page) => Err(anyhow!("The web client stopped ({reason}).")),
        done = work => done.map(Some),
    }
}

async fn run_parts(
    options: &WebOptions,
    home: &Path,
    binary: &Path,
    stop: &CancellationToken,
    children: &mut Children,
) -> anyhow::Result<()> {
    let mut server = None;
    let mut problem = None;
    if options.daemon {
        server = running_server(home).await;
        match &server {
            Some(found) => {
                let health = get(found, "/api/health").await?;
                let running = health["version"].as_str().unwrap_or_default();
                println!("[nerve] Using the running Nerve server ({running}).");
                if running != VERSION {
                    println!(
                        "[nerve] This is version {VERSION}. If the page cannot connect, update and restart that server."
                    );
                }
            }
            None => {
                println!("[nerve] Starting the Nerve server for {}", home.display());
                let mut server = start_server(home).await?;
                children.server_input = server.stdin.take();
                children.server = Some(server);
            }
        }
        let Some((ready, reason)) = while_running(stop, children, server_ready(home)).await? else {
            return Ok(());
        };
        (server, problem) = (Some(ready), reason);
    }
    // A server that waits for a decision about its data has no settings yet.
    let mut tunnel = None;
    if let Some(server) = &server
        && options.tailscale
        && problem.is_none()
    {
        let Some(url) = while_running(stop, children, enable_tunnel(server)).await? else {
            return Ok(());
        };
        tunnel = Some(url);
    }

    let page_port = page_tailscale_port(tunnel.as_deref());
    let mut command = Process::new(binary);
    command.args(["--port", &options.port.to_string()]);
    if options.tailscale {
        command.args(["--tailscale-port", &page_port.to_string()]);
    }
    if let Some(dist) = &options.dist {
        command.args(["--dist", dist]);
    }
    children.page = Some(command.spawn().context("cannot start the web client")?);

    if let Some(server) = &server {
        let local = format!("http://127.0.0.1:{}", options.port);
        let answering = async {
            let client = client()?;
            while !client
                .get(&local)
                .send()
                .await
                .is_ok_and(|reply| reply.status().is_success())
            {
                sleep(Duration::from_millis(100)).await;
            }
            browser_code(server, LINK_TTL_SECONDS).await
        };
        let Some(code) = while_running(stop, children, answering).await? else {
            return Ok(());
        };
        let page = tunnel
            .as_deref()
            .and_then(|tunnel| url::Url::parse(tunnel).ok())
            .and_then(|tunnel| {
                tunnel
                    .host_str()
                    .map(|host| format!("https://{host}:{page_port}"))
            })
            .unwrap_or(local);
        if let Some(problem) = &problem {
            eprintln!("\n[nerve] {problem}");
            eprintln!(
                "[nerve] Open the web client below on this machine to choose how to continue."
            );
            if options.tailscale {
                eprintln!(
                    "[nerve] Private access stays off until then. Start this command again afterwards to turn it on."
                );
            }
        }
        let url = tunnel.as_deref().unwrap_or(&server.url);
        let home_flag = options
            .home
            .as_ref()
            .map(|home| format!(" --home {home}"))
            .unwrap_or_default();
        println!("\n  Web client:    {page}");
        println!("  Nerve server:  {url}");
        println!("  Pairing code:  {code}\n");
        println!("  Or open this link, which fills in both (once, within 5 minutes):");
        println!("  {}\n", connect_link(&page, url, &code));
        println!("  Another code:  npx @nervekit/web@{VERSION} pair{home_flag}");
        println!("  Stop:          Ctrl+C\n");
    }
    while_running(stop, children, std::future::pending::<anyhow::Result<()>>()).await?;
    Ok(())
}
