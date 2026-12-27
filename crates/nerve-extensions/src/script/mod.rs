//! Reading a script's text without running it: the risk scan and the result rewrite.
//!
//! The scan is a heuristic with known gaps, copied as they are (permission follow-ups,
//! section 2). The nested checks of the calls a script makes are what protect.

mod classifier;
mod literals;
mod result;
mod risk;
mod tokenizer;

pub use classifier::{
    ScanMethod, ScanRegistry, ScannedCall, ScriptClassification, classify_arguments,
    classify_script,
};
pub use result::result_expressions;
pub use risk::{MethodRisk, ScriptRisk};
pub use tokenizer::{SlashAfterCloser, Token, TokenKind, tokenize};
