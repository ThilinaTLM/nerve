use super::{parse, parse_scanned};

fn parsed(text: &str) -> (String, Option<String>) {
    parse(text).expect("an address")
}

#[test]
fn an_address_needs_no_scheme_or_path() {
    assert_eq!(parsed(" box.ts.net:8443/x ").0, "https://box.ts.net:8443");
    assert_eq!(parsed("http://127.0.0.1:44085").0, "http://127.0.0.1:44085");
}

#[test]
fn a_link_carries_the_code_and_may_name_another_server() {
    assert_eq!(
        parsed("https://box.ts.net/#pair=AB-12"),
        ("https://box.ts.net".into(), Some("AB-12".into()))
    );
    assert_eq!(
        parsed("http://localhost:5272/#server=https%3A%2F%2Fbox.ts.net&pair=AB-12"),
        ("https://box.ts.net".into(), Some("AB-12".into()))
    );
}

#[test]
fn a_direct_link_names_the_servers_key() {
    let key = "ae58ff8833241ac82d6ff7611046ed67b5072d142c588d0063e942d9a75502b6";
    let link = format!("iroh://{key}/#pair=AB-CD");
    let address = format!("iroh://{key}");
    assert_eq!(parse_scanned(&link), Some((address, "AB-CD".into())));
    assert_eq!(parse("iroh://box/#pair=AB-CD"), None);
}

#[test]
fn nothing_usable_is_refused() {
    assert_eq!(parse("  "), None);
    assert_eq!(parse("ftp://box"), None);
}

#[test]
fn a_scanned_code_must_be_a_pairing_link() {
    assert_eq!(
        parse_scanned("https://a.ts.net/#pair=AB-CD"),
        Some(("https://a.ts.net".into(), "AB-CD".into()))
    );
    assert_eq!(parse_scanned("https://example.com/menu"), None);
    assert_eq!(parse_scanned("hello"), None);
}
