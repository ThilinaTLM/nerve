use super::*;

fn options(args: &[&str]) -> anyhow::Result<WebOptions> {
    parse(&args.iter().map(|arg| (*arg).to_owned()).collect::<Vec<_>>())
}

#[test]
fn the_command_line_is_strict() {
    let parsed = options(&["--", "pair", "--ttl=60", "--port", "4000"]).unwrap();
    assert_eq!(
        (parsed.command, parsed.ttl_seconds, parsed.port),
        (Command::Pair, 60, 4000)
    );
    assert_eq!(
        options(&["serve"]).unwrap_err().to_string(),
        "Unknown command: serve"
    );
    assert_eq!(
        options(&["--ttl", "10"]).unwrap_err().to_string(),
        "--ttl needs a number from 30 to 300."
    );
}
