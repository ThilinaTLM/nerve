//! What waits for the user or does not work: configuration to review,
//! conversations waiting, running work and notifications. Models the Hub
//! owns; the bell, the island, the marker and Settings observe them.

pub mod config;
pub mod entries;
pub mod health;
pub mod inbox;
pub mod island;
pub mod island_model;

pub use config::Attention;
pub use inbox::Inbox;
pub use island_model::IslandModel;
