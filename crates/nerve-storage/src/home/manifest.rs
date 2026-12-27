//! `manifest.json`. Both released versions are strict: an unknown field makes the home
//! unreadable, so none is ever added.

use serde::Serialize;
use serde_json::{Map, Value};

/// Why a home is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdmissionKind {
    TooOld,
    ManifestInvalid,
    LedgerUnexpected,
    LayoutUnrecognized,
}

impl AdmissionKind {
    pub fn as_str(self) -> &'static str {
        match self {
            AdmissionKind::TooOld => "too_old",
            AdmissionKind::ManifestInvalid => "manifest_invalid",
            AdmissionKind::LedgerUnexpected => "ledger_unexpected",
            AdmissionKind::LayoutUnrecognized => "layout_unrecognized",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum HomeClass {
    Standard,
    Disposable,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LedgerEntry {
    pub id: String,
    pub checksum: String,
    pub applied_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    format: &'static str,
    pub version: u8,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub home_class: Option<HomeClass>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub migrations: Option<Vec<LedgerEntry>>,
}

impl Manifest {
    pub const FORMAT: &'static str = "nerve-home";

    /// The manifest of a newly initialized home.
    pub fn current(home_class: HomeClass, migrations: Vec<LedgerEntry>) -> Self {
        Manifest {
            format: Self::FORMAT,
            version: 2,
            home_class: Some(home_class),
            migrations: Some(migrations),
        }
    }

    /// `None` for anything the released schema rejects.
    pub fn parse(value: &Value) -> Option<Self> {
        let object = value.as_object()?;
        only_keys(object, &["format", "version", "homeClass", "migrations"])?;
        if object.get("format")?.as_str()? != Self::FORMAT {
            return None;
        }
        let version = object.get("version")?.as_f64()?;
        if version != 1.0 && version != 2.0 {
            return None;
        }
        let home_class = match object.get("homeClass") {
            None if version == 1.0 => None,
            Some(value) => Some(match value.as_str()? {
                "standard" => HomeClass::Standard,
                "disposable" => HomeClass::Disposable,
                _ => return None,
            }),
            None => return None,
        };
        let migrations = match object.get("migrations") {
            None => None,
            Some(value) => Some(
                value
                    .as_array()?
                    .iter()
                    .map(ledger_entry)
                    .collect::<Option<Vec<_>>>()?,
            ),
        };
        Some(Manifest {
            format: Self::FORMAT,
            version: version as u8,
            home_class,
            migrations,
        })
    }
}

fn ledger_entry(value: &Value) -> Option<LedgerEntry> {
    let object = value.as_object()?;
    only_keys(object, &["id", "checksum", "appliedAt"])?;
    let text = |key: &str| object.get(key)?.as_str().map(str::to_owned);
    let entry = LedgerEntry {
        id: text("id")?,
        checksum: text("checksum")?,
        applied_at: text("appliedAt")?,
    };
    let hex = entry.checksum.len() == 64
        && entry
            .checksum
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte));
    (hex && crate::time::is_utc_datetime(&entry.applied_at)).then_some(entry)
}

fn only_keys(object: &Map<String, Value>, known: &[&str]) -> Option<()> {
    object
        .keys()
        .all(|key| known.contains(&key.as_str()))
        .then_some(())
}
