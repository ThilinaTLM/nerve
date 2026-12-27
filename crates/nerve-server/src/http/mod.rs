//! The HTTP base: listener, request identity, host guard, CORS, static files.

pub mod app;
pub mod auth;
pub mod body;
pub mod boot;
pub mod client;
pub mod cors;
pub mod detach;
pub mod error;
pub mod host;
pub mod listener;
pub mod path;
pub mod routes;
pub mod static_files;
