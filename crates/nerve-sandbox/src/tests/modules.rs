use super::*;
use crate::{HostCalls, PersistentOptions, PersistentSandbox, SandboxLimits, strip_types};
use tokio::sync::Semaphore;

struct NoHost;

#[async_trait::async_trait]
impl HostCalls for NoHost {
    async fn call(&self, _: u32, _: String, _: String) -> std::result::Result<String, String> {
        Err("no host".into())
    }
}

async fn load(files: &[(&str, &str)]) -> std::result::Result<String, String> {
    let modules = files
        .iter()
        .map(|(path, source)| ((*path).to_owned(), strip_types(source).unwrap()))
        .collect();
    let prelude = "globalThis.load = async () => (await import('./index.ts')).default;";
    let options = PersistentOptions {
        preludes: vec![prelude.into()],
        modules: Arc::new(modules),
        limits: SandboxLimits::default(),
        host: Arc::new(NoHost),
        uncounted_host_methods: Vec::new(),
    };
    let slots = Arc::new(Semaphore::new(1));
    let sandbox = PersistentSandbox::open(options, slots).await.unwrap();
    let loaded = sandbox.invoke("load", "null".into()).await;
    loaded.map_err(|error| error.message)
}

#[tokio::test(flavor = "multi_thread")]
async fn imports_files_of_the_folder() {
    let loaded = load(&[
        (
            "index.ts",
            "import { a } from './lib/a.ts';\nexport default a as string;",
        ),
        (
            "lib/a.ts",
            "import { b } from '../b';\nexport const a: string = b + '!';",
        ),
        ("b.ts", "export const b = 'b';"),
    ]);
    assert_eq!(loaded.await.unwrap(), "\"b!\"");
}

#[tokio::test(flavor = "multi_thread")]
async fn refuses_everything_else() {
    let missing = load(&[("index.ts", "import './gone.ts';")])
        .await
        .unwrap_err();
    assert!(
        missing.contains("./gone.ts") && missing.contains("no such file"),
        "{missing}"
    );
    let package = load(&[("index.ts", "import 'zod';")]).await.unwrap_err();
    assert!(package.contains("packages cannot be imported"), "{package}");
    let outside = load(&[("index.ts", "import '../../etc/x.ts';")])
        .await
        .unwrap_err();
    assert!(outside.contains("../../etc/x.ts"), "{outside}");
}
