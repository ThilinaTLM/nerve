use super::*;

#[test]
fn a_code_works_once_however_it_is_typed() {
    let codes = PairingCodes::default();
    let issued = codes.create(PairingPurpose::Browser, 600, 0).unwrap();
    assert_eq!(issued.code.len(), 9);
    assert_eq!(issued.expires_at, 600_000);
    let typed = issued
        .code
        .to_lowercase()
        .replace('-', " ")
        .replace('0', "o")
        .replace('1', "l");
    assert_eq!(
        codes.redeem(&typed, "a", 1),
        Redeem::Ok(PairingPurpose::Browser)
    );
    assert_eq!(codes.redeem(&issued.code, "a", 1), Redeem::Invalid);
}

#[test]
fn expires_and_dies_after_five_wrong_guesses() {
    let codes = PairingCodes::default();
    let first = codes.create(PairingPurpose::Browser, 1, 0).unwrap();
    assert_eq!(codes.redeem(&first.code, "a", 1000), Redeem::Invalid);

    let second = codes.create(PairingPurpose::Browser, 600, 0).unwrap();
    for guess in 0..5 {
        assert_eq!(
            codes.redeem("nope", &format!("ip{guess}"), 1),
            Redeem::Invalid
        );
    }
    assert_eq!(codes.redeem(&second.code, "b", 1), Redeem::Invalid);
}

#[test]
fn ten_failures_block_the_address() {
    let codes = PairingCodes::default();
    for _ in 0..10 {
        codes.redeem("nope", "a", 0);
    }
    assert_eq!(
        codes.redeem("nope", "a", 0),
        Redeem::RateLimited { retry_after: 30 }
    );
    assert_eq!(codes.redeem("nope", "b", 0), Redeem::Invalid);
}

#[test]
fn a_blocked_address_does_not_block_another() {
    let codes = PairingCodes::default();
    for _ in 0..10 {
        codes.redeem("NOPE-NOPE", "9.9.9.9", 0);
    }
    let issued = codes.create(PairingPurpose::Browser, 120, 0).unwrap();
    assert!(matches!(
        codes.redeem(&issued.code, "9.9.9.9", 0),
        Redeem::RateLimited { retry_after } if retry_after > 0
    ));
    assert_eq!(
        codes.redeem(&issued.code, "8.8.8.8", 0),
        Redeem::Ok(PairingPurpose::Browser)
    );
}
