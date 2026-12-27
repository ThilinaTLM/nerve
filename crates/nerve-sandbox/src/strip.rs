//! TypeScript type stripping with the output, codes and messages of Node's
//! `stripTypeScriptTypes(code, { mode: "strip" })`.
//!
//! `swc_ts_fast_strip` is pinned to the version Node's `amaro` wraps. Move the pin only
//! with a corpus run (`tests/fixtures/strip-corpus.mjs`): other versions print
//! different output.

use std::sync::{Arc, Mutex};
use swc_common::{
    GLOBALS, Globals, SourceMap,
    errors::{DiagnosticBuilder, DiagnosticId, Emitter, HANDLER, Handler},
    sync::Lrc,
};
use swc_ts_fast_strip::{Options, operate};

#[derive(Clone, Debug, thiserror::Error)]
#[error("{message}")]
pub struct StripError {
    /// Node's error code.
    pub code: &'static str,
    pub message: String,
}

type Diagnostics = Arc<Mutex<Option<(Option<String>, String)>>>;

/// Keeps the first diagnostic.
struct Capture(Diagnostics);

impl Emitter for Capture {
    fn emit(&mut self, db: &mut DiagnosticBuilder<'_>) {
        let code = match &db.code {
            Some(DiagnosticId::Error(code) | DiagnosticId::Lint(code)) => Some(code.clone()),
            None => None,
        };
        let mut first = self.0.lock().unwrap();
        first.get_or_insert_with(|| (code, db.message()));
    }
}

/// Replaces types with spaces, so positions match the source.
pub fn strip_types(code: &str) -> Result<String, StripError> {
    let first = Diagnostics::default();
    let cm: Lrc<SourceMap> = Lrc::default();
    let handler = Handler::with_emitter(true, false, Box::new(Capture(first.clone())));
    // Deserialised, not `Default`: only this way the parser gets amaro's syntax options.
    let options: Options = serde_json::from_value(serde_json::json!({
        "mode": "strip-only", "deprecatedTsModuleAsError": true
    }))
    .expect("static options");
    let result = GLOBALS.set(&Globals::default(), || {
        HANDLER.set(&handler, || {
            operate(&cm, &handler, code.to_string(), options)
        })
    });
    let first = first.lock().unwrap().take();
    // As amaro: any diagnostic fails the call, also when `operate` returned code.
    let (kind, message) = match (result, first) {
        (Ok(output), None) => return Ok(output.code),
        (_, Some(first)) => first,
        (Err(error), None) => (None, error.message),
    };
    Err(StripError {
        code: if kind.as_deref() == Some("UnsupportedSyntax") {
            "ERR_UNSUPPORTED_TYPESCRIPT_SYNTAX"
        } else {
            "ERR_INVALID_TYPESCRIPT_SYNTAX"
        },
        message,
    })
}

#[cfg(test)]
#[path = "tests/strip.rs"]
mod tests;
