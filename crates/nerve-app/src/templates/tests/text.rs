use nerve_client::contracts::PromptTemplateSource;

use super::*;

fn template(name: &str, text: &str) -> PromptTemplate {
    PromptTemplate {
        name: name.into(),
        text: text.into(),
        source: PromptTemplateSource::User,
        state: PromptTemplateState::Active,
        overridden: false,
    }
}

#[test]
fn inserts_the_copied_text_as_it_is() {
    let (text, caret) = expand(
        "Seen: {{cursor}}\n{{clipboard}}",
        "{{cursor}} /pr\r\nx\r\n\n",
    );
    assert_eq!(text, "Seen: \n{{cursor}} /pr\nx");
    assert_eq!(caret, "Seen: ".len());
    assert_eq!(expand("a {{clipboard}} b", ""), ("a  b".into(), 4));
}

#[test]
fn placing_the_cursor_again_moves_it() {
    let text = "a {{cursor}}b c";
    let end = text.len();
    let (moved, caret) = place(text, end..end, CURSOR);
    assert_eq!((moved.as_str(), caret), ("a b c{{cursor}}", moved.len()));
    let (moved, caret) = place(&moved, 0..1, CURSOR);
    assert_eq!((moved.as_str(), caret), ("{{cursor}} b c", CURSOR.len()));
    let (twice, _) = place("{{clipboard}}", 0..0, CLIPBOARD);
    assert_eq!(twice, "{{clipboard}}{{clipboard}}");
}

#[test]
fn commands_have_only_what_a_file_name_may_have() {
    assert_eq!(suggested_name("Before you push, run it"), "before-you-push");
    assert_eq!(suggested_name("— {{clipboard}} Don't stop"), "don-t-stop");
    assert_eq!(command_name(" Push  Check!"), "push-check");
    assert_eq!(command_name(&"a".repeat(80)).len(), 64);
    assert_eq!(command_name("überall"), "berall");
}

#[test]
fn the_typed_command_comes_first() {
    let mut declined = template("pr-old", "");
    declined.state = PromptTemplateState::Declined;
    let mut replaced = template("pr", "built-in");
    replaced.overridden = true;
    let all = [
        template("merge-with-pr", ""),
        template("pr-title", ""),
        template("pr", "Open it"),
        template("ship", "Improve the prose"),
        declined,
        replaced,
    ];
    let names = |query: &str| -> Vec<String> {
        matching(&all, query).into_iter().map(|t| t.name).collect()
    };
    assert_eq!(names("pr"), ["pr", "pr-title", "merge-with-pr"]);
    assert_eq!(names("prose"), ["ship"]);
    assert!(names("usr").is_empty());
}
