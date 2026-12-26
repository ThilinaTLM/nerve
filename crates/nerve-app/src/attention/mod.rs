//! What waits for the user or does not work: configuration to review,
//! conversations waiting, running work and notifications, and the alerts
//! about them. Models the Hub
//! owns; the bell, the island, the marker and Settings observe them.

pub mod config;
pub mod delivery;
pub mod entries;
pub mod health;
pub mod inbox;
pub mod island;
pub mod island_model;
pub mod policy;
pub mod profile_diff;
pub mod profiles;
#[cfg_attr(target_family = "wasm", path = "../browser/sounds.rs")]
mod sounds;
pub(crate) mod system;
pub mod upgrade_report;

pub use config::Attention;
pub use delivery::{Clicked, Delivery};
pub use inbox::Inbox;
pub use island_model::IslandModel;
pub use profiles::ProfileUpdates;
