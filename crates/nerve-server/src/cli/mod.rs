//! The subcommands. They run before any daemon setup.

pub mod history;
pub mod migrate;
pub mod pair;
pub mod secrets;
pub mod storage;
// The browser client's program is shipped for Linux only.
#[cfg(unix)]
mod web;
#[cfg(unix)]
mod web_options;

/// The hidden subcommand of one Git metadata read, which the server runs.
pub const GIT_READER: &str = "git-read";

/// The exit code of the subcommand `args` names, or `None` to start the daemon.
pub async fn dispatch(args: &[String]) -> Option<u8> {
    let result = match args.first().map(String::as_str)? {
        "pair" => pair::run(&args[1..]).await,
        "storage" => storage::run(&args[1..]).await,
        #[cfg(unix)]
        "web" => return Some(web::run(&args[1..]).await),
        #[cfg(not(unix))]
        "web" => Err(anyhow::anyhow!("`web` runs on Linux only.")),
        "migrate" => migrate::run(&args[1..]).await,
        GIT_READER => {
            let input = args.get(1).cloned().unwrap_or_default();
            nerve_git::git::read::run_reader_child(input).await;
            Ok(())
        }
        _ => return None,
    };
    Some(match result {
        Ok(()) => 0,
        Err(error) => {
            eprintln!("{error:#}");
            1
        }
    })
}
