//! Skill loading, approval and catalogs. Prompt templates, `formatSkillInvocation` and the
//! custom base prompt have no caller and are not ported.

pub mod builtin;
pub mod cli;
pub mod digest;
pub mod discovery;
pub mod ignore;
pub mod loader;

pub use loader::{Diagnostic, Level, Skill, load_skills};
