use super::*;

#[test]
fn corrects_only_what_the_rules_allow() {
    let cases: &[(&str, &[&str], &str)] = &[
        ("Open nerve kit.", &[], "Open nerve kit."),
        (
            "Ask nerve kit to build it.",
            &["NerveKit"],
            "Ask NerveKit to build it.",
        ),
        ("The nervekit docs.", &["Nerve Kit"], "The Nerve Kit docs."),
        (
            "Is it nerve kit, or something else?",
            &["NerveKit"],
            "Is it NerveKit, or something else?",
        ),
        (
            "It was nerve. Kit came later.",
            &["NerveKit"],
            "It was nerve. Kit came later.",
        ),
        (
            "use kuber netes here",
            &["Kubernetes"],
            "use Kubernetes here",
        ),
        ("the sub agent runs", &["Subagent"], "the Subagent runs"),
        ("nerve kitt", &["NerveKit"], "NerveKit"),
        ("a sub-agent runs", &["Subagent"], "a Subagent runs"),
        (
            "Use kubernetis here.",
            &["Kubernetes"],
            "Use kubernetis here.",
        ),
        ("I reach for it", &["React"], "I reach for it"),
        ("it reacts fast", &["React"], "it reacts fast"),
        ("my nerves", &["Nerve"], "my nerves"),
        ("two configs", &["Config"], "two configs"),
        ("the ma t is wet", &["Matt"], "the ma t is wet"),
        ("an anthro pick model", &["Anthropic"], "an Anthropic model"),
        ("an anth rope model", &["Anthropic"], "an anth rope model"),
        ("a lu bernetes", &["Kubernetes"], "a lu bernetes"),
        (
            "meet jo nas today",
            &["Jonah", "Jonan"],
            "meet jo nas today",
        ),
        ("meet Jonah today", &["Jonan", "Jonah"], "meet Jonah today"),
        (
            "meet jon ahh today",
            &["Jonan", "Jonah"],
            "meet Jonah today",
        ),
        ("the nerve is here", &["Nerve"], "the nerve is here"),
        ("nervekit", &["NerveKit"], "nervekit"),
        ("nerve kit", &["NerveKit"], "NerveKit"),
        (
            "NerveKit and Nerve Kit",
            &["NerveKit", "Nerve Kit"],
            "NerveKit and Nerve Kit",
        ),
        ("run node js now", &["Node.js"], "run Node.js now"),
        (
            "nerve kit uses kuber netes",
            &["NerveKit", "Kubernetes"],
            "NerveKit uses Kubernetes",
        ),
        ("go to ai", &["AI", "Go"], "go to ai"),
    ];
    for (source, vocabulary, expected) in cases {
        let vocabulary: Vec<String> = vocabulary.iter().map(ToString::to_string).collect();
        assert_eq!(
            correct_vocabulary(source, &vocabulary),
            *expected,
            "{source}"
        );
    }
}
