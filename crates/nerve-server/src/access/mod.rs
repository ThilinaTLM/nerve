//! Who may call the daemon: the local token, paired devices and the rules
//! shared by HTTP requests and WebSocket upgrades.

pub mod cookies;
pub mod gate;
pub mod limiter;
