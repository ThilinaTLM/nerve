//! Status badges: the small pictures in a README that a service draws (a CI
//! run, a package version). They are the only pictures that Nerve gets from
//! the web to show a file, so the client that asks for one and the server that
//! gets it agree here on what may be one.

use url::Url;

/// The largest file of a badge.
pub const MAX_BADGE_BYTES: usize = 256 * 1024;
const MAX_ADDRESS: usize = 2048;

/// Whether `address` may be a badge's: an HTTPS address whose host or path
/// says so, as those of badge services (`img.shields.io`, `badge.fury.io`,
/// `badgen.net`) and of badges that sites draw themselves do
/// (`…/workflows/ci.yml/badge.svg`, `codecov.io/…/graph/badge.svg`).
pub fn is_badge_address(address: &str) -> bool {
    if address.len() > MAX_ADDRESS {
        return false;
    }
    let Ok(url) = Url::parse(address) else {
        return false;
    };
    let named = |text: &str| {
        let text = text.to_ascii_lowercase();
        text.contains("badge") || text.contains("shields")
    };
    url.scheme() == "https"
        && url.username().is_empty()
        && url.password().is_none()
        && (url.domain().is_some_and(named) || named(url.path()))
}

#[cfg(test)]
#[path = "tests/badge.rs"]
mod tests;
