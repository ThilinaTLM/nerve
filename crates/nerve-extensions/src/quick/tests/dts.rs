//! The reference's `sdk-dts.test.ts`.

use super::*;

#[test]
fn a_signature_splits_into_its_doc_line_and_declaration() {
    assert_eq!(
        parse_signature("/**  Reads. */\n\tread(a: string): void"),
        (Some("Reads."), "read(a: string): void")
    );
    assert_eq!(parse_signature("read(): void"), (None, "read(): void"));
    let two_lines = "/** a\nb */ read()";
    assert_eq!(parse_signature(two_lines), (None, two_lines));
}
