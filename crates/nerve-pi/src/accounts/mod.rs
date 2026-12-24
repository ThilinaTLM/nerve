//! Extension and integration accounts: rows of the `account` table with one sealed
//! credential each. `nerve-pi` is the only writer of the table.

pub mod blob;
pub mod provider;
pub mod repository;
pub mod vault;
