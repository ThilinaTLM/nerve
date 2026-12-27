use serde_json::Value;

use super::*;

#[derive(Default)]
struct Published(Mutex<Vec<Value>>);

impl Notices for Published {
    fn publish(&self, _kind: &str, data: Value) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(data);
    }
    fn publish_ephemeral(&self, kind: &str, data: Value) {
        self.publish(kind, data);
    }
}

fn setup() -> (Activities, Arc<Published>) {
    let published = Arc::new(Published::default());
    (Activities::new(published.clone()), published)
}

fn input(id: &str) -> ActivityStart {
    ActivityStart {
        id: Some(id.to_owned()),
        kind: "test".to_owned(),
        title: id.to_owned(),
        ..Default::default()
    }
}

struct Actions(Activities);

#[async_trait]
impl ActivityActions for Actions {
    fn can_cancel(&self) -> bool {
        true
    }
    fn can_retry(&self) -> bool {
        true
    }
    async fn cancel(&self) -> Result<bool, ServiceError> {
        Ok(true)
    }
    async fn retry(&self) -> Result<String, ServiceError> {
        let next = self.0.start(input("next"), Arc::new(NoActions))?;
        Ok(next.id().to_owned())
    }
}

#[tokio::test]
async fn follows_one_activity_through_cancel_failure_and_retry() {
    let (activities, published) = setup();
    let handle = activities
        .start(input("a"), Arc::new(Actions(activities.clone())))
        .expect("start");
    assert!(activities.start(input("a"), Arc::new(NoActions)).is_err());
    assert!(activities.cancel("a").await.accepted);
    assert!(!activities.cancel("a").await.accepted);
    assert!(!activities.retry("a").await.accepted);
    assert_eq!(activities.dismiss("a"), 0);
    handle.fail("broke");
    handle.succeed();
    let entry = activities.list().remove(0);
    assert_eq!(entry.status, ActivityStatus::Failed);
    assert_eq!((entry.actions.cancel, entry.actions.retry), (false, true));
    let retried = activities.retry("a").await;
    assert_eq!(retried.activity_id.as_deref(), Some("next"));
    assert_eq!(activities.list()[0].id, "next");
    assert_eq!(activities.clear(), 1);
    let last = published
        .0
        .lock()
        .expect("lock")
        .last()
        .cloned()
        .expect("event");
    assert_eq!(last["removed"], true);
    assert_eq!(last["activity"]["id"], "a");
}

#[tokio::test]
async fn keeps_notices_and_the_newest_finished_and_interrupts_on_dispose() {
    let (activities, _) = setup();
    activities
        .report_notice(Notice {
            id: "n".to_owned(),
            kind: "conversation.unreadable".to_owned(),
            title: "1".to_owned(),
            ..Default::default()
        })
        .expect("notice");
    for index in 0..FINISHED_LIMIT + 2 {
        let handle = activities
            .start(input(&index.to_string()), Arc::new(NoActions))
            .expect("start");
        handle.succeed();
    }
    assert_eq!(activities.list().len(), FINISHED_LIMIT + 1);
    assert_eq!(activities.dismiss("n"), 0);
    activities
        .start(input("running"), Arc::new(NoActions))
        .expect("start");
    activities.dispose();
    assert_eq!(activities.list()[0].status, ActivityStatus::Interrupted);
    assert!(
        activities
            .start(input("late"), Arc::new(NoActions))
            .is_err()
    );
}

struct Index;

#[async_trait]
impl ConversationIndex for Index {
    async fn identity(&self, id: &str) -> Result<Option<ConversationIdentity>, ServiceError> {
        Ok((id != "gone").then(|| ConversationIdentity {
            title: " ".to_owned(),
            project_id: "proj_a".to_owned(),
            project_name: "A".to_owned(),
        }))
    }
    async fn delete(&self, _id: &str) -> Result<(), ServiceError> {
        Ok(())
    }
}

#[tokio::test]
async fn lists_unreadable_conversations_in_one_notice_until_deleted() {
    let (activities, _) = setup();
    let unreadable = UnreadableConversations::new(activities.clone(), Arc::new(Index));
    unreadable.report("c1", "bad").await;
    unreadable.report("gone", "bad").await;
    unreadable.report("c2", "worse").await;
    let entry = activities.list().remove(0);
    assert_eq!(entry.title, "2 conversations couldn't be loaded");
    let listed = entry.unreadable_conversations.expect("list");
    assert_eq!(listed[0].title, "c1");
    let ids = ["c1", "c1", "unknown", "c2"].map(str::to_owned);
    assert_eq!(unreadable.delete(&ids).await.expect("delete"), 2);
    assert!(activities.list().is_empty());
}
