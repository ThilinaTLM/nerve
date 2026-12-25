use super::browser::validate_directory_name;
use super::media::{RangeRequest, parse_byte_range};

#[test]
fn byte_ranges_follow_the_route() {
    let bytes = |start, end| RangeRequest::Bytes { start, end };
    assert_eq!(parse_byte_range(Some("bytes=2-"), 10), bytes(2, 9));
    assert_eq!(parse_byte_range(Some("bytes=-3"), 10), bytes(7, 9));
    assert_eq!(parse_byte_range(Some("bytes=5-2"), 10), RangeRequest::Full);
    assert_eq!(parse_byte_range(Some("bytes=0-1,3-4"), 10), RangeRequest::Full);
    assert_eq!(
        parse_byte_range(Some("bytes=10-"), 10),
        RangeRequest::Unsatisfiable
    );
}

#[test]
fn windows_folder_names_are_checked_only_there() {
    assert!(validate_directory_name("con.txt", "linux").is_ok());
    assert!(validate_directory_name("con.txt", "windows").is_err());
    assert!(validate_directory_name("a/b", "linux").is_err());
}
