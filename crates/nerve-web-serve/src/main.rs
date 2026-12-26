//! `nerve-web-serve`: Nerve's browser client in one program. It only serves
//! the client; on the page, the user names the Nerve server to connect to.
//!
//! ```sh
//! nerve-web-serve                  # http://127.0.0.1:3750
//! nerve-web-serve --port 4000
//! nerve-web-serve --tailscale      # also https://<this machine>.<tailnet>.ts.net:8443
//! nerve-web-serve --dist <dir>     # serve a build from disk (development)
//! ```

use std::net::Ipv4Addr;
use std::path::PathBuf;

use anyhow::{Context as _, Result, bail};
use tokio::net::TcpListener;

mod files;
mod server;
mod tailscale;

use files::Files;

const DEFAULT_PORT: u16 = 3750;

struct Args {
    port: u16,
    dist: Option<PathBuf>,
    /// The HTTPS port to publish on the tailnet.
    tailscale: Option<u16>,
}

fn parse_args() -> Result<Args> {
    let mut parsed = Args {
        port: DEFAULT_PORT,
        dist: None,
        tailscale: None,
    };
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let mut value = || args.next().with_context(|| format!("{arg} needs a value"));
        match arg.as_str() {
            "--port" => parsed.port = value()?.parse().context("--port needs a number")?,
            "--dist" => parsed.dist = Some(value()?.into()),
            "--tailscale" => parsed.tailscale = Some(tailscale::DEFAULT_PORT),
            "--tailscale-port" => {
                let port = value()?
                    .parse()
                    .context("--tailscale-port needs a number")?;
                parsed.tailscale = Some(port);
            }
            "-h" | "--help" => {
                println!(
                    "nerve-web-serve [--port <n>] [--tailscale | --tailscale-port <n>] [--dist <dir>]"
                );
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
        None => {
            bail!("this build has no browser client; use `cargo xtask web-build --serve` or --dist")
        }
    };
    // This machine only. Other devices come in through Tailscale, whose HTTPS
    // the page needs: browsers give no clipboard to a page without it.
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, args.port))
        .await
        .with_context(|| format!("opening port {}", args.port))?;
    let address = listener.local_addr()?;
    println!("The Nerve web client is at http://{address}");
    let Some(port) = args.tailscale else {
        server::serve(listener, files).await;
        return Ok(());
    };
    tokio::select! {
        () = server::serve(listener, files) => Ok(()),
        result = tailscale::publish(address, port) => result,
    }
}
