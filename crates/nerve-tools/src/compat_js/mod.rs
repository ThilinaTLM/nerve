//! QuickJS hosts for the four JavaScript libraries whose behaviour the tools keep:
//! `minimatch`, `shell-quote`, `typebox` and `node-html-markdown`.
//!
//! They are bundled into one file (`compat/build.mjs`) that ships in the server package's
//! `sandbox/` folder. [`PolicyHost`] blocks, so never call it from a database job or
//! straight from an async task.

mod engine;
mod html;
mod policy;

pub use engine::{CompatBundle, JsError};
pub use html::{HTML_MAX_BYTES, HtmlError, HtmlHost};
pub use policy::{PolicyHost, SchemaError, ShellEntry};
