//! Single-use tickets that open one WebSocket: a browser cannot send an
//! `Authorization` header with an upgrade. Memory only.

use std::collections::VecDeque;
use std::sync::Mutex;

use super::gate::Principal;
use super::random::{self, RandomError};

const LIFETIME_MS: i64 = 30_000;
const MAX_PENDING: usize = 1000;

#[derive(Default)]
pub struct SocketTickets {
    /// Oldest first.
    tickets: Mutex<VecDeque<(String, Principal, i64)>>,
}

impl SocketTickets {
    pub fn issue(&self, principal: Principal, now: i64) -> Result<String, RandomError> {
        let ticket = random::secret()?;
        let mut tickets = self.tickets.lock().unwrap_or_else(|e| e.into_inner());
        tickets.retain(|(_, _, expires_at)| *expires_at > now);
        while tickets.len() >= MAX_PENDING {
            tickets.pop_front();
        }
        tickets.push_back((ticket.clone(), principal, now + LIFETIME_MS));
        Ok(ticket)
    }

    pub fn redeem(&self, ticket: &str, now: i64) -> Option<Principal> {
        let mut tickets = self.tickets.lock().unwrap_or_else(|e| e.into_inner());
        let index = tickets.iter().position(|(t, _, _)| t == ticket)?;
        let (_, principal, expires_at) = tickets.remove(index)?;
        (expires_at > now).then_some(principal)
    }
}

#[cfg(test)]
#[path = "tests/tickets.rs"]
mod tests;
