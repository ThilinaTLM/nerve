//! Which account kinds an extension may use and where their credentials may go. Port of
//! `contracts/src/domains/extensions/platforms.ts`.

use nerve_contracts::{AccountKind, AccountKindProvider, PlatformUse};
use nerve_pi::accounts::extension::origin_matches;
use url::Url;

/// The `scheme://host` part of a web origin pattern.
fn host_of(pattern: &str) -> Option<&str> {
    let start = ["http://", "https://"]
        .into_iter()
        .find(|scheme| pattern.starts_with(scheme))?
        .len();
    let end = pattern[start..]
        .find('/')
        .map_or(pattern.len(), |at| start + at);
    (end > start).then(|| &pattern[..end])
}

/// Whether `origin` lies within `definition`; `*` alone covers everything.
pub fn origin_covers(definition: &str, origin: &str) -> bool {
    if definition == "*" {
        return true;
    }
    if origin == "*" {
        return false;
    }
    let (Some(own), Some(wide)) = (host_of(origin), host_of(definition)) else {
        return false;
    };
    own.to_lowercase() == wide.to_lowercase()
        || Url::parse(own).is_ok_and(|url| origin_matches(&url, definition))
}

/// The definition's (filled) origins narrowed to the declared ones. It never widens.
pub fn narrow_origins(definition: &[String], declared: Option<&[String]>) -> Vec<String> {
    let Some(declared) = declared else {
        return definition.to_vec();
    };
    declared
        .iter()
        .filter(|origin| definition.iter().any(|wide| origin_covers(wide, origin)))
        .cloned()
        .collect()
}

/// Whether accounts of `kind` can be signed in with the scopes of `use_`.
fn can_grant_scopes(kind: &AccountKind, use_: &PlatformUse) -> bool {
    use_.scopes.as_ref().is_none_or(Vec::is_empty)
        || matches!(&kind.provider, Some(AccountKindProvider::Variant0 { .. }))
}

/// The kinds of `kinds` an extension's use of a platform may select.
pub fn kinds_for_use<'a>(kinds: &'a [AccountKind], use_: &PlatformUse) -> Vec<&'a AccountKind> {
    kinds
        .iter()
        .filter(|kind| {
            let covered = use_.origins.as_ref().is_none_or(|origins| {
                let own = kind.origins.as_deref().unwrap_or_default();
                origins
                    .iter()
                    .all(|origin| own.iter().any(|wide| origin_covers(wide, origin)))
            });
            kind.platform.as_deref() == Some(use_.platform.as_str())
                && covered
                && can_grant_scopes(kind, use_)
        })
        .collect()
}
