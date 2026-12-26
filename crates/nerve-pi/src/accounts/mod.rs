//! Extension and integration accounts: rows of the `account` table with one sealed
//! credential each. `nerve-pi` is the only writer of the table.

pub mod blob;
pub mod extension;
pub mod health;
pub mod levels;
pub mod oauth2;
pub mod provider;
pub mod refresh;
pub mod repository;
pub mod service;
pub mod uses;
pub mod vault;
