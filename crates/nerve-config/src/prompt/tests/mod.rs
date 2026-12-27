use super::*;

#[tokio::test]
async fn context_files_stay_within_the_project() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("p");
    std::fs::create_dir_all(project.join("a/b")).unwrap();
    for path in ["AGENTS.md", "p/AGENTS.md", "p/a/b/AGENTS.md"] {
        std::fs::write(dir.path().join(path), path).unwrap();
    }
    let files = project_context_files(&project.join("a/b"), &project)
        .await
        .unwrap();
    let contents: Vec<&str> = files.iter().map(|f| f.content.as_str()).collect();
    assert_eq!(contents, ["p/AGENTS.md", "p/a/b/AGENTS.md"]);
    let outside = project_context_files(dir.path(), &project).await.unwrap();
    assert_eq!(outside.len(), 1);
}

#[test]
fn sections_are_ordered_and_an_override_replaces_the_base() {
    let tools = ["read".to_owned(), "subagent_prompt".to_owned()];
    let files = [ContextFile {
        path: "/p/a&b".into(),
        content: "rules \n\n".into(),
    }];
    let skills = [Skill {
        name: "s".into(),
        description: "<d>".into(),
        content: String::new(),
        file_path: "/s/SKILL.md".into(),
        disable_model_invocation: false,
    }];
    let profiles = [AgentProfileLine {
        name: "explore".into(),
        when_to_use: "look".into(),
        permission: "Independent child policy".into(),
    }];
    let mut options = SystemPrompt {
        selected_tools: Some(&tools),
        cwd: "C:\\x",
        date: "2026-01-02",
        context_files: &files,
        skills: &skills,
        agent_profiles: &profiles,
        instructions: Some(" be brief "),
        ..Default::default()
    };
    let prompt = build_system_prompt(&options);
    let tail = prompt.split_once("</guidelines>\n\n").unwrap().1;
    let system = system_line(std::env::consts::OS);
    let expected = "<instructions>\nbe brief\n</instructions>\n\n<project_instructions path=\"/p/a&amp;b\">\nrules\n</project_instructions>\n\n<available_skills>\n- s: &lt;d&gt; (path: /s/SKILL.md)\n</available_skills>\n\n<available_agent_profiles>\n- explore: look (permission: Independent child policy)\n</available_agent_profiles>\n\n<environment>\n{system}\nCurrent date: 2026-01-02\nCurrent working directory: C:/x\n</environment>";
    assert_eq!(tail, expected.replace("{system}", system));
    options.system_prompt = Some("");
    assert_eq!(build_system_prompt(&options), " be brief ");
}

fn prompt(options: SystemPrompt<'_>) -> String {
    build_system_prompt(&SystemPrompt {
        cwd: "/w",
        ..options
    })
}

#[test]
fn the_default_guidelines_are_only_the_agreed_lines() {
    for tools in [vec!["read"], vec!["read", "ask_user", "plan_present"]] {
        let tools: Vec<String> = tools.into_iter().map(str::to_owned).collect();
        let text = prompt(SystemPrompt {
            selected_tools: Some(&tools),
            ..Default::default()
        });
        assert!(text.starts_with(
            "You are Nerve's coding agent, working in the user's project. Keep responses concise.\n\n"
        ));
        let guidelines = text
            .split_once("<guidelines>\n")
            .and_then(|(_, rest)| rest.split_once("\n</guidelines>"))
            .map(|(inner, _)| inner);
        assert_eq!(
            guidelines,
            Some(
                [
                    "- Continue until the task is complete or blocked by a user decision.",
                    "- Read a skill first when the task matches its description; resolve its relative paths from the skill directory.",
                    "- While async work runs, do independent work or end your turn with a brief status. Completion notifications resume you; never sleep or poll just to wait.",
                    "- Make independent lookups (reads, searches, listings) as parallel tool calls in one turn.",
                    "- Responses render as Markdown with Mermaid; use diagrams for complex relationships or flows, otherwise prose.",
                ]
                .join("\n")
                .as_str()
            )
        );
        for absent in [
            "<tool_rules>",
            "<working_rules>",
            "<agent_instructions>",
            "<mode_controls>",
            "<plan_mode",
            "plan_dir",
            "Conversation mode",
        ] {
            assert!(!text.contains(absent), "{absent}");
        }
    }
}

#[test]
fn profiles_are_listed_only_with_the_creation_tool() {
    let profiles = [AgentProfileLine {
        name: "explore".into(),
        when_to_use: "Research".into(),
        permission: "Read only".into(),
    }];
    for tools in [vec![], vec!["subagent_status".to_owned()]] {
        let text = prompt(SystemPrompt {
            selected_tools: Some(&tools),
            agent_profiles: &profiles,
            ..Default::default()
        });
        assert!(!text.contains("<available_agent_profiles>"));
    }
    let tools = ["subagent_prompt".to_owned()];
    let text = prompt(SystemPrompt {
        selected_tools: Some(&tools),
        ..Default::default()
    });
    assert!(!text.contains("<available_agent_profiles>"));
}

#[test]
fn appended_text_follows_the_base_and_an_override_keeps_the_instructions() {
    let text = prompt(SystemPrompt {
        append_system_prompt: Some("Append content"),
        instructions: Some("Profile instructions"),
        ..Default::default()
    });
    let at = |part: &str| text.find(part).unwrap();
    assert!(at("</guidelines>") < at("Append content"));
    assert!(at("Append content") < at("<instructions>"));

    let exact = prompt(SystemPrompt {
        system_prompt: Some("Exact custom base"),
        instructions: Some("Profile instructions\n\nConversation instructions"),
        ..Default::default()
    });
    assert_eq!(
        exact,
        "Exact custom base\n\nProfile instructions\n\nConversation instructions"
    );
    let empty = prompt(SystemPrompt {
        system_prompt: Some(""),
        ..Default::default()
    });
    assert_eq!(empty, "");
}

#[tokio::test]
async fn only_instruction_and_append_files_of_the_project_are_read() {
    let dir = tempfile::tempdir().unwrap();
    let write = |path: &str, text: &str| {
        let path = dir.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    write("AGENTS.md", "Above project");
    write("p/AGENTS.md", "Root instructions");
    write("p/packages/AGENTS.md", "Package instructions");
    write("p/packages/a/AGENTS.md", "Working instructions");
    write("p/sibling/AGENTS.md", "Unrelated instructions");
    write("p/.nerve/SYSTEM.md", "Project system");
    write("p/.nerve/APPEND_SYSTEM.md", "Project append");
    write("p/packages/a/.nerve/APPEND_SYSTEM.md", "Nested append");
    let project = dir.path().join("p");
    let files = project_context_files(&project.join("packages/a"), &project)
        .await
        .unwrap();
    let contents: Vec<&str> = files.iter().map(|f| f.content.as_str()).collect();
    assert_eq!(
        contents,
        [
            "Root instructions",
            "Package instructions",
            "Working instructions"
        ]
    );
    let append = append_system_prompt(&project).await.unwrap();
    assert_eq!(append.as_deref(), Some("Project append"));
}

#[test]
fn the_environment_names_the_system_and_its_shell() {
    assert!(system_line("windows").contains("Git Bash"));
    assert!(system_line("macos").contains("BSD"));
    assert!(system_line("linux").starts_with("Operating system: Linux."));
}
