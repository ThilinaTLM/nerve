use super::*;

struct Fake(bool);

#[async_trait]
impl CliRunner for Fake {
    async fn run(&self, args: &[&str]) -> Result<String, CliError> {
        match args {
            ["skills", "list"] => Ok("core\tBrowse\n\ndogfood\tTest\n".to_owned()),
            ["skills", "get", name, "--full"] if self.0 || *name == "core" => Ok(format!(
                "---\nname: {name}\ndescription: Use {name}\n---\nbody\n"
            )),
            _ => Err(CliError::Failed("boom".to_owned())),
        }
    }
}

#[tokio::test]
async fn stages_renamed_skills_and_removes_them_on_close() {
    let catalog = CliSkillCatalog::new(CliSkillSource::BrowserValet, Arc::new(Fake(true)));
    catalog.start().await;
    let skills = catalog.skills();
    let names: Vec<&str> = skills.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["bvl-core", "bvl-dogfood"]);
    let file = skills[0].file_path.clone();
    let staged = std::fs::read_to_string(&file).unwrap();
    assert!(staged.starts_with("---\nname: bvl-core\n"), "{staged}");
    catalog.close();
    assert!(catalog.skills().is_empty() && !file.exists());
}

#[tokio::test]
async fn one_failure_leaves_the_catalog_empty() {
    let catalog = CliSkillCatalog::new(CliSkillSource::BrowserValet, Arc::new(Fake(false)));
    catalog.start().await;
    assert!(catalog.skills().is_empty());
}

struct Hosted;

#[async_trait]
impl CliRunner for Hosted {
    async fn run(&self, args: &[&str]) -> Result<String, CliError> {
        let names = [
            "core",
            "agentcore",
            "poppy",
            "protected-vercel-deployments",
            "slack",
            "vercel",
            "vercel-sandbox",
            "dogfood",
        ];
        if args.get(1) == Some(&"--json") {
            let data: Vec<_> = names
                .iter()
                .map(|name| serde_json::json!({"name": name, "description": "Use it"}))
                .collect();
            return Ok(serde_json::json!({"success": true, "data": data}).to_string());
        }
        let name = args[2];
        Ok(format!(
            "---\nname: {name}\ndescription: Use it\n---\nbody\nname: keep\n"
        ))
    }
}

struct Absent;

#[async_trait]
impl CliRunner for Absent {
    async fn run(&self, _: &[&str]) -> Result<String, CliError> {
        Err(CliError::Missing)
    }
}

#[tokio::test]
async fn skills_of_one_service_are_hidden() {
    let catalog = CliSkillCatalog::new(CliSkillSource::AgentBrowser, Arc::new(Hosted));
    catalog.start().await;
    let names: Vec<String> = catalog.skills().into_iter().map(|s| s.name).collect();
    assert_eq!(names, ["core", "dogfood"]);
    catalog.close();
}

#[test]
fn only_the_frontmatter_name_is_prefixed() {
    let hosted = rename_frontmatter("---\nname: core\n---\nname: keep\n", "bvl-core");
    assert_eq!(hosted, "---\nname: bvl-core\n---\nname: keep\n");
}

#[tokio::test]
async fn a_missing_cli_leaves_the_catalog_empty() {
    let catalog = CliSkillCatalog::new(CliSkillSource::BrowserValet, Arc::new(Absent));
    catalog.start().await;
    assert!(catalog.skills().is_empty());
}

/// Answers once `gate` opens, and counts how often it was listed.
struct Slow {
    gate: tokio::sync::Semaphore,
    lists: std::sync::atomic::AtomicUsize,
}

#[async_trait]
impl CliRunner for Slow {
    async fn run(&self, args: &[&str]) -> Result<String, CliError> {
        if args == ["skills", "list"] {
            self.lists.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        }
        let _open = self.gate.acquire().await.unwrap();
        Fake(true).run(args).await
    }
}

#[tokio::test]
async fn a_reader_waits_for_the_load_that_already_runs() {
    let runner = Arc::new(Slow {
        gate: tokio::sync::Semaphore::new(0),
        lists: Default::default(),
    });
    let catalog = Arc::new(CliSkillCatalog::new(
        CliSkillSource::BrowserValet,
        runner.clone(),
    ));
    let background = tokio::spawn({
        let catalog = catalog.clone();
        async move { catalog.start().await }
    });
    let reader = tokio::spawn({
        let catalog = catalog.clone();
        async move {
            catalog.start().await;
            catalog.skills().len()
        }
    });
    tokio::task::yield_now().await;
    assert!(!reader.is_finished());
    runner.gate.add_permits(8);
    assert_eq!(reader.await.unwrap(), 2);
    background.await.unwrap();
    assert_eq!(runner.lists.load(std::sync::atomic::Ordering::SeqCst), 1);
}
