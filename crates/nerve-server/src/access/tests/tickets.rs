use super::*;

#[test]
fn a_ticket_works_once_within_thirty_seconds() {
    let tickets = SocketTickets::default();
    let ticket = tickets.issue(Principal::Local, 0).unwrap();
    assert_eq!(tickets.redeem(&ticket, 1), Some(Principal::Local));
    assert_eq!(tickets.redeem(&ticket, 1), None);
    let late = tickets.issue(Principal::Local, 0).unwrap();
    assert_eq!(tickets.redeem(&late, LIFETIME_MS), None);
}
