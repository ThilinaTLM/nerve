//! Who may call the daemon: the local token, paired devices and the rules
//! shared by HTTP requests and WebSocket upgrades.

pub mod audit;
pub mod clock;
pub mod cookies;
pub mod devices;
pub mod gate;
pub mod limiter;
pub mod pairing;
pub mod push;
pub mod random;
pub mod service;
pub mod sockets;
pub mod tickets;
