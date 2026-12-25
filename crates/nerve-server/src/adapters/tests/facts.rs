use super::*;

#[tokio::test]
async fn projects_and_conversations_are_read_and_a_change_of_projects_raises_the_generation() {
    let root = tempfile::tempdir().unwrap();
    let db = Db::open(root.path().join("core.sqlite"), Arc::new(|_| {})).unwrap();
    let insert = |sql: &'static str| {
        let db = db.clone();
        async move {
            db.call(move |session| {
                session.conn().execute_batch(sql)?;
                Ok::<_, ConfigError>(())
            })
            .await
            .unwrap();
        }
    };
    let facts = Facts::new(db.clone());
    facts.refresh().await.unwrap();
    assert!(facts.projects().is_empty());
    let empty = facts.generation();

    insert(
        "INSERT INTO project (id, name, directory, created_at, updated_at)
           VALUES ('p', 'p', '/p', 'x', 'x');
         INSERT INTO conversation (id, project_id, title, status, status_event_sequence, paused,
           next_input_sequence, created_at, updated_at, working_directory)
           VALUES ('c', 'p', 'c', 'idle', 0, 0, 1, 'x', 'x', '/p/work');
         INSERT INTO conversation (id, project_id, parent_conversation_id, title, status,
           status_event_sequence, paused, next_input_sequence, created_at, updated_at,
           working_directory)
           VALUES ('child', 'p', 'c', 'child', 'idle', 0, 0, 1, 'x', 'x', '/p');",
    )
    .await;
    facts.refresh().await.unwrap();
    assert_eq!(facts.project("p").unwrap().directory, "/p");
    assert!(facts.generation() > empty);
    let generation = facts.generation();
    facts.refresh().await.unwrap();
    assert_eq!(facts.generation(), generation);

    assert_eq!(facts.working_directory("c").as_deref(), Some("/p/work"));
    assert_eq!(facts.children("c").await.unwrap(), ["child"]);
    let child = facts.conversation("child").await.unwrap().unwrap();
    assert_eq!(child.parent_id.as_deref(), Some("c"));
    assert!(facts.conversation("gone").await.unwrap().is_none());
}
