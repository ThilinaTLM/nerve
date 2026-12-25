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
    assert!(file.exists());
    catalog.close();
    assert!(catalog.skills().is_empty() && !file.exists());
}

#[tokio::test]
async fn one_failure_leaves_the_catalog_empty() {
    let catalog = CliSkillCatalog::new(CliSkillSource::BrowserValet, Arc::new(Fake(false)));
    catalog.start().await;
    assert!(catalog.skills().is_empty());
}
