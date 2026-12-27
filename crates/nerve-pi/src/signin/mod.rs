//! Sign-in: the flows, the one-shot loopback listener and the relay of a pasted browser
//! redirect.

pub mod loopback;
mod provider;
pub mod relay;
mod service;

pub use provider::sign_in_provider;
pub use service::{
    FlowResponse, SignInError, SignInInteraction, SignInService, account_subject, failure_detail,
};
