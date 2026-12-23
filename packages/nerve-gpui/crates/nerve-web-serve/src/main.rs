//! `nerve-web-serve`: Nerve's browser client in one program. It serves the
//! embedded client and passes `/api` and `/ws` on to the home's running
//! daemon. Browsers sign in with a pairing code.
//!
//! ```sh
//! nerve-web-serve                  # $NERVE_HOME or ~/.nerve, port 3750
//! nerve-web-serve --home <dir> --port 4000
//! nerve-web-serve --dist <dir>     # serve a build from disk (development)
//! ```

use std::net::{Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context as _, Result, bail};
use nerve_client::{DaemonTarget, default_home};
use tokio::net::TcpListener;

mod files;
mod server;

use files::Files;

const DEFAULT_PORT: u16 = 3750;
/// The longest the daemon allows (`pairingCodeCreateRequestSchema`).
const CODE_SECONDS: u32 = 300;

struct Args {
    home: PathBuf,
    port: u16,
    dist: Option<PathBuf>,
}

fn parse_args() -> Result<Args> {
    let mut parsed = Args {
        home: default_home(),
        port: DEFAULT_PORT,
        dist: None,
    };
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let mut value = || args.next().with_context(|| format!("{arg} needs a value"));
        match arg.as_str() {
            "--home" => parsed.home = value()?.into(),
            "--port" => parsed.port = value()?.parse().context("--port needs a number")?,
            "--dist" => parsed.dist = Some(value()?.into()),
            "-h" | "--help" => {
                println!("nerve-web-serve [--home <dir>] [--port <n>] [--dist <dir>]");
                std::process::exit(0);
            }
            other => bail!("unknown argument {other}"),
        }
    }
    Ok(parsed)
}

#[tokio::main]
async fn main() -> Result<()> {
    let args = parse_args()?;
    let files = match args.dist {
        Some(dist) => Files::Directory(dist),
        None if Files::embedded_available() => Files::Embedded,
        None => bail!("this build has no browser client; use `pnpm gpui:web-serve` or --dist"),
    };
    // This machine only. Other devices need HTTPS in front.
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, args.port))
        .await
        .with_context(|| format!("opening port {}", args.port))?;
    let origin = format!("http://{}", listener.local_addr()?);
    let target = DaemonTarget::new(args.home);

    println!("Nerve is at {origin}");
    tokio::spawn(print_sign_in_link(target.clone(), origin));

    server::serve(listener, files, Arc::new(move || find_daemon(&target))).await
}

fn find_daemon(target: &DaemonTarget) -> Result<SocketAddr> {
    let origin = nerve_client::daemon_origin(target)?;
    let address = origin.strip_prefix("http://").unwrap_or(&origin);
    address.parse().with_context(|| format!("invalid {origin}"))
}

/// Prints the link once the daemon answers; it may start after this program.
async fn print_sign_in_link(target: DaemonTarget, origin: String) {
    let mut waiting = false;
    let code = loop {
        match pairing_code(&target).await {
            Ok(code) => break code,
            Err(e) if !waiting => println!("Waiting for the Nerve server: {e:#}"),
            Err(_) => {}
        }
        waiting = true;
        tokio::time::sleep(Duration::from_secs(1)).await;
    };
    println!(
        "Sign in a new browser within {} minutes: {origin}/#pair={code}\n\
         For another code, run `nerve pair`.",
        CODE_SECONDS / 60
    );
}

/// A single-use code from the daemon, which accepts this program because it
/// can read the home's local token. The code only reaches this terminal.
async fn pairing_code(target: &DaemonTarget) -> Result<String> {
    let request = serde_json::json!({ "purpose": "browser", "ttlSeconds": CODE_SECONDS });
    let reply = nerve_client::access_request(target, "POST", "/pairing-codes", &request).await?;
    let code = reply["code"].as_str().context("the reply has no code")?;
    Ok(code.to_string())
}
