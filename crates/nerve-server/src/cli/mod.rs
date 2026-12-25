//! The subcommands. They run before any daemon setup.

pub mod pair;
pub mod storage;

/// The exit code of the subcommand `args` names, or `None` to start the daemon.
pub async fn dispatch(args: &[String]) -> Option<u8> {
    let result = match args.first().map(String::as_str)? {
        "pair" => pair::run(&args[1..]).await,
        "storage" => storage::run(&args[1..]).await,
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
