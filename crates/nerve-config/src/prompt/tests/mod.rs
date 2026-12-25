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
    assert_eq!(
        tail,
        "<instructions>\nbe brief\n</instructions>\n\n<project_instructions path=\"/p/a&amp;b\">\nrules\n</project_instructions>\n\n<available_skills>\n- s: &lt;d&gt; (path: /s/SKILL.md)\n</available_skills>\n\n<available_agent_profiles>\n- explore: look (permission: Independent child policy)\n</available_agent_profiles>\n\n<environment>\nCurrent date: 2026-01-02\nCurrent working directory: C:/x\n</environment>"
    );
    options.system_prompt = Some("");
    assert_eq!(build_system_prompt(&options), " be brief ");
}
