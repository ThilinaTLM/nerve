use super::*;
use nerve_contracts::ToolRisk;
use std::collections::BTreeMap;

struct Fixed(Arc<Registry>);

#[async_trait]
impl RegistrySource for Fixed {
    async fn registry(&self, _: &Path) -> Result<Arc<Registry>, String> {
        Ok(self.0.clone())
    }
}

#[tokio::test]
async fn a_script_is_scanned_against_the_projects_registry() {
    let registry = Registry::new(|_| None, Vec::new(), BTreeMap::new()).unwrap();
    let scanner = Scanner(Arc::new(Fixed(Arc::new(registry))));
    let args = serde_json::json!({ "code": "await files.write({ path: 'a', data: '' })" });
    let scan = scanner.scan(&args, Path::new("/work")).await.unwrap();
    assert_eq!(scan.risk, ToolRisk::WorkspaceWrite);
    assert_eq!(
        scanner.extension_of("files", Path::new("/work")).await,
        None
    );
    let unknown = scanner
        .scan(&Value::Null, Path::new("/work"))
        .await
        .unwrap();
    assert_eq!(
        (unknown.risk, unknown.admissible),
        (ToolRisk::Destructive, false)
    );
}
