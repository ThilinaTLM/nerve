use super::linux::Ids;

#[test]
fn an_id_belongs_to_the_server_that_gave_it() {
    let mut ids = Ids::default();
    ids.insert("a".into(), ":1.1", 1);
    ids.insert("b".into(), ":1.1", 2);
    assert_eq!(ids.tag(":1.1", 2), Some("b"));
    // A restarted server's id 1 is not the old one.
    assert_eq!(ids.tag(":1.9", 1), None);

    assert_eq!(ids.take("a"), Some((":1.1".to_string(), 1)));
    assert_eq!(ids.tag(":1.1", 1), None);
}
