#[test]
fn parses_comm_with_spaces_and_parentheses() {
    let mut fields = vec!["S", "1", "42"];
    fields.extend(std::iter::repeat_n("0", 16));
    fields.push("98765");
    let stat = format!("123 (a tricky) name) {}", fields.join(" "));
    let parsed = super::parse_stat(&stat).expect("stat should parse");
    assert_eq!(parsed.state, 'S');
    assert_eq!(parsed.process_group_id, 42);
    assert_eq!(parsed.start_time_ticks, "98765");
}
