//! The Nerve daemon.
//!
//! Locks a database job may take, and therefore never held while waiting for the
//! database: none yet.

pub mod access;
pub mod adapters;
pub mod assets;
pub mod cli;
pub mod config;
pub mod daemon;
pub mod diagnostics;
pub mod effects;
pub mod env;
mod files_git;
pub mod http;
pub mod iroh;
pub mod lifecycle;
pub mod network;
pub mod rpc;
pub mod services;
mod shutdown;
pub mod status;
pub mod tls;
pub mod tunnel;
mod wiring;
mod workbench;
pub mod ws;
