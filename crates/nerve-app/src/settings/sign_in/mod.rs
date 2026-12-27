//! Sign-in flows of accounts and model providers: following the daemon's flow
//! (`OAuthFlowSession`) and showing what it asks (`OAuthInteractionPanel`).

mod dialog;
mod flow;
mod panel;

pub use dialog::SignInDialog;
pub use panel::SignInPanel;

/// The description of a sign-in dialog of an account.
pub const ACCOUNT_DESCRIPTION: &str =
    "Complete the sign-in in your browser. Your credentials stay on this computer.";

pub use flow::SignIn;
