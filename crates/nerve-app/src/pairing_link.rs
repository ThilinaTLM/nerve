//! What a user types or pastes to name a Nerve server: its address, or the link
//! that Settings and `nerve pair` show, which also carries the code.

/// A server's address and, from a link, its pairing code. An address without a
/// scheme is taken as HTTPS, which pairing over a network needs.
pub fn parse(text: &str) -> Option<(String, Option<String>)> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    let text = match text.contains("://") {
        true => text.to_string(),
        false => format!("https://{text}"),
    };
    let url = url::Url::parse(&text).ok()?;
    let field = |name: &str| {
        url::form_urlencoded::parse(url.fragment()?.as_bytes())
            .find(|(key, value)| key == name && !value.is_empty())
            .map(|(_, value)| value.into_owned())
    };
    // A page on another address names the server; else the server is the page.
    let server = field("server").unwrap_or_else(|| text.clone());
    let origin = nerve_client::normalize_remote_url(&server).ok()?;
    Some((origin, field("pair")))
}

/// Like [`parse`] for a scanned QR code, which can be anything: only a pairing
/// link counts.
pub fn parse_scanned(text: &str) -> Option<(String, String)> {
    let (origin, code) = parse(text)?;
    Some((origin, code?))
}

#[cfg(test)]
#[path = "tests/pairing_link.rs"]
mod tests;
