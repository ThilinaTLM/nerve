//! Every `quick_script` namespace: the runtime's own, `sdk`, then the extensions'.
//! Description, prelude, discovery and the risk scan all read it.

use super::discovery;
use super::error::SdkError;
use super::method::{Handler, NestedCheck, RunEnv, RunHost};
use crate::script::{MethodRisk, ScanMethod, ScanRegistry, ScannedCall};
use async_trait::async_trait;
use serde::Deserialize;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::Arc;
use tokio_util::sync::CancellationToken;

/// The metadata of a method.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct MethodSpec {
    /// Dotted path under the namespace global, e.g. `issues.search`.
    pub path: String,
    pub risk: Option<MethodRisk>,
    /// A TypeScript method declaration, optionally led by a one-line JSDoc comment.
    pub signature: String,
    pub risk_from_args: bool,
    pub scan_options: Option<Vec<String>>,
    pub direct_tool: Option<String>,
}

pub struct SdkMethod {
    pub namespace: String,
    pub path: String,
    /// Upper bound of the method's effect; the scan and the ceiling start from it.
    pub risk: MethodRisk,
    pub signature: String,
    pub risk_from_args: bool,
    pub scan_options: Option<Vec<String>>,
    pub direct_tool: Option<String>,
    pub handler: Arc<dyn Handler>,
}

impl SdkMethod {
    pub fn new(namespace: &str, spec: MethodSpec, handler: Arc<dyn Handler>) -> Self {
        Self {
            namespace: namespace.to_string(),
            path: spec.path,
            // An undeclared risk is the highest one.
            risk: spec.risk.unwrap_or(MethodRisk::Destructive),
            signature: spec.signature,
            risk_from_args: spec.risk_from_args,
            scan_options: spec.scan_options,
            direct_tool: spec.direct_tool,
            handler,
        }
    }

    pub fn full_name(&self) -> String {
        format!("{}.{}", self.namespace, self.path)
    }

    /// The last part of the path.
    pub fn name(&self) -> &str {
        self.path.rsplit('.').next().unwrap_or(&self.path)
    }
}

/// One `sdk.docs` topic; `id` is the full topic id (`jira/workflows`).
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocTopic {
    pub id: String,
    pub when_to_read: String,
    pub file: String,
    /// The Markdown; filled when the registry is built.
    #[serde(default)]
    pub text: String,
}

/// The namespace global is a function (`image`).
#[derive(Clone, Debug, Deserialize)]
pub struct Callable {
    pub chain: String,
    pub steps: String,
    pub declaration: String,
}

/// Which extension a namespace comes from.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExtensionNamespace {
    pub id: String,
    /// Its name, shown by `sdk.list`.
    pub name: String,
    /// `user` or `project`; absent for a built-in one.
    pub source: Option<String>,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Namespace {
    pub id: String,
    pub summary: String,
    pub rules: Vec<String>,
    /// TypeScript shapes its signatures name.
    pub types: String,
    pub docs: Vec<DocTopic>,
    pub callable: Option<Callable>,
    pub listed_when_configured: bool,
    #[serde(skip)]
    pub methods: Vec<SdkMethod>,
    /// Absent for the runtime's own namespaces.
    #[serde(skip)]
    pub extension: Option<ExtensionNamespace>,
    /// Trusted classic script defining helper globals.
    #[serde(skip)]
    pub helpers: Option<String>,
    /// A line about what is configured, shown above the namespace's declarations.
    #[serde(skip)]
    pub configuration: Option<Arc<dyn NamespaceConfiguration>>,
}

#[async_trait]
pub trait NamespaceConfiguration: Send + Sync {
    async fn read(&self, env: &RunEnv) -> Option<String>;
}

impl Namespace {
    /// Text an installed extension wrote says so: it is that extension's claim.
    pub fn attribution(&self) -> Option<String> {
        let extension = self.extension.as_ref()?;
        let source = extension.source.as_ref()?;
        Some(format!("{}, {source} extension", extension.id))
    }
}

/// The runtime's own namespaces as the old server declares them.
#[derive(Deserialize)]
struct Declared {
    #[serde(flatten)]
    namespace: Namespace,
    #[serde(rename = "methods")]
    specs: Vec<MethodSpec>,
}

const RUNTIME_NAMESPACES: &str = include_str!("../../js/sdk/runtime-namespaces.json");

fn runtime_doc(file: &str) -> &'static str {
    match file {
        "artifacts.md" => include_str!("../../js/sdk/docs/artifacts.md"),
        "documents.md" => include_str!("../../js/sdk/docs/documents.md"),
        "editing.md" => include_str!("../../js/sdk/docs/editing.md"),
        "images.md" => include_str!("../../js/sdk/docs/images.md"),
        "mcp.md" => include_str!("../../js/sdk/docs/mcp.md"),
        _ => "",
    }
}

/// A method without an implementation in this build.
struct Unimplemented(String);

#[async_trait]
impl Handler for Unimplemented {
    async fn prepare(
        &self,
        _: Vec<Value>,
        _: &Arc<RunEnv>,
    ) -> Result<super::PreparedCall, SdkError> {
        Err(SdkError::new(
            super::HostErrorCode::ServerError,
            format!("{} is not available in this build.", self.0),
        ))
    }
}

pub struct Registry {
    pub namespaces: Vec<Namespace>,
    /// Limits the extensions declare, by `{{limit:<name>}}` name.
    pub limits: BTreeMap<String, u64>,
    /// Method by full name: namespace and method index.
    index: HashMap<String, (usize, usize)>,
}

impl Registry {
    /// Builds the registry. `handler` supplies the implementations of the runtime's
    /// own methods (`sdk.*` is built in); `extensions` are the extensions' namespaces.
    pub fn new(
        mut handler: impl FnMut(&str) -> Option<Arc<dyn Handler>>,
        extensions: Vec<Namespace>,
        limits: BTreeMap<String, u64>,
    ) -> Result<Self, String> {
        let declared: Vec<Declared> =
            serde_json::from_str(RUNTIME_NAMESPACES).map_err(|e| e.to_string())?;
        let mut namespaces = Vec::new();
        for Declared {
            mut namespace,
            specs,
        } in declared
        {
            let id = namespace.id.clone();
            for topic in &mut namespace.docs {
                topic.text = runtime_doc(&topic.file).to_string();
            }
            namespace.methods = specs
                .into_iter()
                .map(|spec| {
                    let name = format!("{id}.{}", spec.path);
                    let handler =
                        handler(&name).unwrap_or_else(|| Arc::new(Unimplemented(name.clone())));
                    SdkMethod::new(&id, spec, handler)
                })
                .collect();
            namespaces.push(namespace);
        }
        namespaces.push(discovery::namespace());
        namespaces.extend(extensions);
        let mut index = HashMap::new();
        for (n, namespace) in namespaces.iter().enumerate() {
            if namespaces[..n].iter().any(|other| other.id == namespace.id) {
                return Err(format!("Duplicate namespace '{}'.", namespace.id));
            }
            for (m, method) in namespace.methods.iter().enumerate() {
                index.insert(method.full_name(), (n, m));
            }
        }
        Ok(Self {
            namespaces,
            limits,
            index,
        })
    }

    pub fn find(&self, name: &str) -> Option<&SdkMethod> {
        let (namespace, method) = self.index.get(name)?;
        Some(&self.namespaces[*namespace].methods[*method])
    }

    pub fn namespace(&self, id: &str) -> Option<&Namespace> {
        self.namespaces.iter().find(|n| n.id == id)
    }

    pub fn method_names(&self) -> Vec<String> {
        self.namespaces
            .iter()
            .flat_map(|n| n.methods.iter().map(SdkMethod::full_name))
            .collect()
    }
}

/// The registry as the risk scan reads it.
pub struct Scan {
    pub registry: Arc<Registry>,
    pub cwd: PathBuf,
}

#[async_trait]
impl ScanRegistry for Scan {
    fn is_global(&self, name: &str) -> bool {
        matches!(name, "files" | "image" | "web")
            || self
                .registry
                .namespace(name)
                .is_some_and(|n| !n.methods.is_empty())
    }

    fn method(&self, name: &str) -> Option<ScanMethod> {
        let method = self.registry.find(name)?;
        Some(ScanMethod {
            product: method.namespace.clone(),
            risk: method.risk,
            direct: method.direct_tool.is_some(),
            risk_from_args: method.risk_from_args,
            scan_options: method.scan_options.clone(),
        })
    }

    async fn operation_checks(&self, name: &str, args: Vec<Value>) -> Option<Vec<ScannedCall>> {
        let method = self.registry.find(name)?;
        let env = RunEnv::new(
            RunHost {
                cwd: self.cwd.clone(),
                conversation_dir: None,
                availability: BTreeMap::new(),
                ports: Default::default(),
            },
            self.registry.clone(),
            CancellationToken::new(),
        );
        let prepared = method.handler.prepare(args, &env).await.ok()?;
        Some(
            prepared
                .checks
                .into_iter()
                .filter_map(|check| match check {
                    NestedCheck::Operation(check) => Some(ScannedCall {
                        operation: check.operation,
                        risk: check.risk,
                        targets: Some(check.targets),
                    }),
                    NestedCheck::Direct(_) => None,
                })
                .collect(),
        )
    }
}
