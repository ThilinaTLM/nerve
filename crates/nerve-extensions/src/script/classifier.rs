//! Finds the SDK calls in a script. Anything that is not a plain `global.path(...)` call
//! on a known method (bracket access, aliasing, `globalThis`, `eval`) counts as
//! destructive, because the scan cannot tell what it reaches.

use super::literals::{call_arguments, call_targets, literal_value, scan_options_value};
use super::risk::{MethodRisk, ScriptRisk};
use super::tokenizer::{SlashAfterCloser, Token, TokenKind, tokenize};
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// What the scan needs to know about one SDK method.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanMethod {
    /// The global the method is under.
    pub product: String,
    pub risk: MethodRisk,
    /// Checked as a direct tool at run time, not as an operation.
    #[serde(default)]
    pub direct: bool,
    /// The risk depends on argument values.
    #[serde(default)]
    pub risk_from_args: bool,
    /// The options that alone decide the authorization.
    #[serde(default)]
    pub scan_options: Option<Vec<String>>,
}

/// One SDK call that policy checks as an operation.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScannedCall {
    /// `<namespace>.<path>`.
    pub operation: String,
    pub risk: MethodRisk,
    /// Normalized resources; absent when the arguments are not literal.
    #[serde(default)]
    pub targets: Option<Vec<String>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ScriptClassification {
    pub risk: ScriptRisk,
    /// What was found, for people: `confluence.pages.update ×2 (98506)`.
    pub operations: Vec<String>,
    pub calls: Vec<ScannedCall>,
    /// Every call with an effect is one of `calls`. Only then may operation rules admit
    /// the script.
    pub admissible: bool,
}

/// The SDK registry as the scan sees it.
#[async_trait]
pub trait ScanRegistry: Send + Sync {
    /// Whether `name` is a global that reaches the host.
    fn is_global(&self, name: &str) -> bool;
    /// The method of a dotted name such as `jira.issues.get`.
    fn method(&self, name: &str) -> Option<ScanMethod>;
    /// The operation checks the method's own `authorize` yields for these arguments,
    /// so targets are normalized as at run time. `None` when it rejects them.
    async fn operation_checks(&self, name: &str, args: Vec<Value>) -> Option<Vec<ScannedCall>>;
}

/// Ways to reach an SDK global or run code without naming it.
const ESCAPES: [&str; 6] = [
    "eval",
    "Function",
    "globalThis",
    "self",
    "constructor",
    "__proto__",
];
/// Namespaces whose calls are checked as direct tools, not as operations.
const DIRECT_PRODUCTS: [&str; 3] = ["web", "files", "image"];

/// The calls found under one name, in order of appearance.
struct Found {
    name: String,
    count: usize,
    risk: ScriptRisk,
    targets: Vec<String>,
}

#[derive(Default)]
struct Scan {
    found: Vec<Found>,
    calls: Vec<ScannedCall>,
    opaque: bool,
}

/// How policy checks a recorded call.
#[derive(PartialEq)]
enum Check {
    /// As an operation; it is listed in `calls`.
    Operation,
    None,
    /// Operation rules cannot decide it.
    Other,
}

impl Scan {
    fn record(&mut self, name: &str, risk: ScriptRisk, targets: Vec<String>, check: Check) {
        let index = self
            .found
            .iter()
            .position(|f| f.name == name)
            .unwrap_or_else(|| {
                self.found.push(Found {
                    name: name.to_string(),
                    count: 0,
                    risk: ScriptRisk::Read,
                    targets: Vec::new(),
                });
                self.found.len() - 1
            });
        let found = &mut self.found[index];
        found.count += 1;
        found.risk = found.risk.higher(risk);
        for target in targets {
            if !found.targets.contains(&target) {
                found.targets.push(target);
            }
        }
        self.opaque |= check == Check::Other;
    }

    fn opaque(&mut self, name: String) {
        self.record(&name, ScriptRisk::Destructive, Vec::new(), Check::Other);
    }

    fn finish(self) -> ScriptClassification {
        let risk = self
            .found
            .iter()
            .fold(ScriptRisk::Read, |risk, found| risk.higher(found.risk));
        let operations = self
            .found
            .into_iter()
            .map(|found| {
                let mut line = found.name;
                if found.count > 1 {
                    line.push_str(&format!(" ×{}", found.count));
                }
                if !found.targets.is_empty() {
                    line.push_str(&format!(" ({})", found.targets.join(", ")));
                }
                line
            })
            .collect();
        ScriptClassification {
            risk,
            operations,
            calls: self.calls,
            admissible: !self.opaque,
        }
    }
}

fn text(tokens: &[Token], index: Option<usize>) -> &str {
    index
        .and_then(|i| tokens.get(i))
        .map_or("", |token| token.text.as_str())
}

async fn literal_checks(
    name: &str,
    method: &ScanMethod,
    args: &[Vec<Token>],
    registry: &dyn ScanRegistry,
) -> Option<Vec<ScannedCall>> {
    let values: Option<Vec<Value>> = args.iter().map(|a| literal_value(a)).collect();
    let values = match values {
        Some(values) => values,
        None => vec![scan_options_value(args, method.scan_options.as_deref()?)?],
    };
    registry.operation_checks(name, values).await
}

async fn classify_tokens(tokens: &[Token], registry: &dyn ScanRegistry) -> ScriptClassification {
    let mut scan = Scan::default();
    for (i, token) in tokens.iter().enumerate() {
        let before = i.checked_sub(1);
        if token.kind == TokenKind::Str
            && text(tokens, before) == "["
            && text(tokens, Some(i + 1)) == "]"
            && ESCAPES.contains(&token.text.as_str())
        {
            scan.opaque(format!("[\"{}\"] (not analysable)", token.text));
            continue;
        }
        if token.kind != TokenKind::Id {
            continue;
        }
        let name = token.text.as_str();
        // Escapes count wherever they appear, including as properties.
        let is_property = before.is_some_and(|b| tokens[b].is_punct("."));
        let next = text(tokens, Some(i + 1));
        // `url.host` is harmless; the sandbox's `host.call(...)` is an escape when called.
        let host = !is_property
            && name == "host"
            && (next == "[" || (next == "." && text(tokens, Some(i + 2)) == "call"));
        if ESCAPES.contains(&name) || host {
            scan.opaque(format!("{name} (not analysable)"));
            continue;
        }
        if is_property {
            // `this.jira` reaches the global when `this` is the global object.
            if registry.is_global(name) && text(tokens, i.checked_sub(2)) == "this" {
                scan.opaque(format!("this.{name} (not analysable)"));
            }
            continue;
        }
        if !registry.is_global(name) {
            continue;
        }
        // `{ files: 1 }` names a property, not the global.
        if next == ":" && matches!(text(tokens, before), "{" | ",") {
            continue;
        }

        let mut path = name.to_string();
        let mut dotted = false;
        let mut j = i + 1;
        while text(tokens, Some(j)) == "."
            && tokens.get(j + 1).is_some_and(|t| t.kind == TokenKind::Id)
        {
            path.push('.');
            path.push_str(&tokens[j + 1].text);
            dotted = true;
            j += 2;
        }
        if text(tokens, Some(j)) == "." && text(tokens, Some(j + 1)) == "(" {
            j += 1;
        }
        let called = text(tokens, Some(j)) == "(";
        // `image(handle)` returns a chain whose every operation is a read-only host call.
        if path == "image" && called {
            let targets = call_targets(&call_arguments(tokens, j));
            scan.record("image", ScriptRisk::Read, targets, Check::Other);
            continue;
        }
        let Some(method) = registry.method(&path).filter(|_| dotted && called) else {
            scan.opaque(format!("{path} (not a direct call)"));
            continue;
        };
        let args = call_arguments(tokens, j);
        let targets = call_targets(&args);
        let declared = ScriptRisk::from(method.risk);
        if method.risk == MethodRisk::None {
            scan.record(&path, declared, targets, Check::None);
        } else if DIRECT_PRODUCTS.contains(&method.product.as_str()) || method.direct {
            scan.record(&path, declared, targets, Check::Other);
        } else {
            // Literal arguments: the method's own authorization decides the risk.
            let checks = literal_checks(&path, &method, &args, registry).await;
            if method.risk_from_args && checks.is_none() {
                scan.opaque(format!("{path} (computed method)"));
                continue;
            }
            let decided = checks
                .iter()
                .flatten()
                .map(|check| ScriptRisk::from(check.risk))
                .reduce(ScriptRisk::higher);
            scan.record(
                &path,
                decided.unwrap_or(declared),
                targets,
                Check::Operation,
            );
            match checks {
                Some(checks) => scan.calls.extend(checks),
                None => scan.calls.push(ScannedCall {
                    operation: path,
                    risk: method.risk,
                    targets: None,
                }),
            }
        }
    }
    scan.finish()
}

/// Scans a script.
pub async fn classify_script(code: &str, registry: &dyn ScanRegistry) -> ScriptClassification {
    let division = tokenize(code, SlashAfterCloser::Division);
    let regex = tokenize(code, SlashAfterCloser::Regex);
    let mut first = classify_tokens(&division, registry).await;
    if division == regex {
        return first;
    }
    // The readings disagree: report the riskier, and every operation either found.
    let second = classify_tokens(&regex, registry).await;
    first.risk = first.risk.higher(second.risk);
    for operation in second.operations {
        if !first.operations.contains(&operation) {
            first.operations.push(operation);
        }
    }
    let mut calls: Vec<ScannedCall> = Vec::new();
    for call in first.calls.into_iter().chain(second.calls) {
        if !calls.contains(&call) {
            calls.push(call);
        }
    }
    first.calls = calls;
    first.admissible &= second.admissible;
    first
}

/// Scans the arguments of a `quick_script` call.
pub async fn classify_arguments(args: &Value, registry: &dyn ScanRegistry) -> ScriptClassification {
    match args.get("code").and_then(Value::as_str) {
        Some(code) => classify_script(code, registry).await,
        None => ScriptClassification {
            risk: ScriptRisk::Destructive,
            operations: Vec::new(),
            calls: Vec::new(),
            admissible: false,
        },
    }
}

#[cfg(test)]
#[path = "tests/classifier.rs"]
mod tests;
