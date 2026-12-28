//! Reading the installed extensions of one folder and loading the ones the user allowed.
//! Port of `read-installed.ts`, `load-installed.ts` and `content-hash.ts`.

use crate::host::Extension;
use crate::personal;
use nerve_compat::path::RealPath as _;
use nerve_config::skills::ignore::{IGNORE_FILE_NAMES, IgnoreRules};
use nerve_contracts::{Diagnostic, InstalledExtensionManifest};
use nerve_sandbox::{PersistentOptions, PersistentSandbox, SandboxLimits, runtime_slots};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

const MANIFEST_BYTES: u64 = 1024 * 1024;
const BUNDLE_BYTES: u64 = 8 * 1024 * 1024;
const DOC_BYTES: u64 = 256 * 1024;
const ICON_BYTES: u64 = 16 * 1024;
const OLDEST_SDK: &str = "0.41.0";
const LUCIDE_ICONS: [&str; 6] = ["blocks", "eye", "globe", "image-plus", "layers", "workflow"];

pub(super) fn diagnostic(level: &str, code: &str, message: impl Into<String>) -> Diagnostic {
    let value = json!({ "level": level, "code": code, "message": message.into() });
    nerve_contracts::decode(&value).expect("diagnostic")
}

/// An extension folder as read from disk, before consent.
#[derive(Clone, Debug, Default)]
pub struct Installed {
    pub folder_name: String,
    pub folder: PathBuf,
    /// The validated manifest.
    pub manifest: Option<Value>,
    pub diagnostics: Vec<Diagnostic>,
    pub incompatible: Option<String>,
    pub sdk_version: Option<String>,
}

type Version = ([u64; 3], Option<String>);

fn version(text: &str) -> Option<Version> {
    let (numbers, pre) = match text.split_once('-') {
        Some((numbers, pre)) => (numbers, Some(pre.to_owned())),
        None => (text, None),
    };
    let mut parts = numbers.split('.').map(|p| p.parse::<u64>().ok());
    let version = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some((version, pre))
}

/// A prerelease is older than its release; `None` for text that is not a version.
fn older(a: &str, b: &str) -> Option<bool> {
    let (a, b) = (version(a)?, version(b)?);
    Some(if a.0 != b.0 {
        a.0 < b.0
    } else {
        match (a.1, b.1) {
            (Some(a), Some(b)) => a < b,
            (Some(_), None) => true,
            (None, _) => false,
        }
    })
}

fn incompatibility(sdk: &str, nerve: &str) -> Option<String> {
    if older(sdk, OLDEST_SDK) == Some(true) {
        return Some(format!(
            "Built with SDK {sdk}, older than the {OLDEST_SDK} this Nerve loads. Upgrade @nervekit/extension-sdk and rebuild with `nerve-ext build` (ask the agent in the Forge profile to do it)."
        ));
    }
    (older(nerve, sdk) == Some(true)).then(|| {
        format!(
            "Built with SDK {sdk}, newer than this Nerve ({nerve}). Update Nerve, or install @nervekit/extension-sdk@{nerve} and rebuild with `nerve-ext build` (ask the agent in the Forge profile to do it)."
        )
    })
}

/// A regular file inside `dist/`, at most `max` bytes.
pub(super) fn read_asset(dist: &Path, file: &str, max: u64) -> Result<String, String> {
    let relative = Path::new(file);
    let drive = file.as_bytes().get(1) == Some(&b':');
    if file.is_empty()
        || file.contains('\0')
        || file.starts_with(['/', '\\'])
        || drive
        || relative.is_absolute()
    {
        return Err(format!("'{file}' is not a relative path inside dist/."));
    }
    let outside = || format!("'{file}' is outside dist/.");
    if relative.components().any(|c| c == Component::ParentDir) {
        return Err(outside());
    }
    let root = dist.realpath().map_err(|e| e.to_string())?;
    let path = root.join(relative).realpath().map_err(|e| e.to_string())?;
    if !path.starts_with(&root) {
        return Err(outside());
    }
    let info = path.metadata().map_err(|e| e.to_string())?;
    if !info.is_file() {
        return Err(format!("'{file}' is not a file."));
    }
    if info.len() > max {
        return Err(format!("'{file}' is larger than {} KB.", max / 1024));
    }
    std::fs::read_to_string(path).map_err(|e| e.to_string())
}

fn svg_problem(svg: &str) -> Option<&'static str> {
    let pattern = |p: &str| regex::Regex::new(p).expect("pattern");
    if svg.len() as u64 > ICON_BYTES {
        return Some("is larger than 16 KB");
    }
    if svg.contains("<!--") {
        return Some("must not contain comments");
    }
    let Some(root) = pattern(r"(?i)<svg\b[^>]*>").find(svg) else {
        return Some("has no <svg> root");
    };
    let view = pattern(r#"(?i)\sviewBox\s*=\s*["']([^"']*)["']"#).captures(root.as_str());
    let numbers: Vec<f64> = view
        .iter()
        .flat_map(|c| c[1].split(|c: char| c.is_whitespace() || c == ','))
        .filter(|part| !part.is_empty())
        .map(|part| part.parse().unwrap_or(f64::NAN))
        .collect();
    let square = numbers.len() == 4
        && numbers.iter().all(|n| n.is_finite())
        && numbers[2] > 0.0
        && numbers[2] == numbers[3];
    if !square {
        return Some("needs a square viewBox");
    }
    if pattern(r"(?i)<\s*(script|foreignObject|image)\b").is_match(svg) {
        return Some("must not contain <script>, <foreignObject> or <image>");
    }
    if pattern(r"(?i)\son[a-z]+\s*=").is_match(svg) {
        return Some("must not contain event attributes");
    }
    let outside = |found: &str| !found.trim().starts_with(['#', '"', '\'']);
    let hrefs = pattern(r#"(?i)\b(?:xlink:)?href\s*=\s*["']([^"']*)["']"#);
    let urls = pattern(r"(?i)url\(\s*([^)]*?)\s*\)");
    let local_url = |u: &str| u.trim_start_matches(['"', '\'']).trim().starts_with('#');
    if hrefs.captures_iter(svg).any(|c| outside(&c[1]))
        || urls.captures_iter(svg).any(|c| !local_url(&c[1]))
    {
        return Some("must not reference anything outside the file");
    }
    if pattern(r"(?i)@import").is_match(svg) {
        return Some("must not use @import");
    }
    None
}

fn check_icon(id: &str, icon: &str, dist: &Path) -> Result<(), String> {
    if !icon.ends_with(".svg") {
        if LUCIDE_ICONS.contains(&icon) {
            return Ok(());
        }
        return Err(format!(
            "{id}: unknown icon '{icon}'. Use one of {}, or a relative path ending in .svg.",
            LUCIDE_ICONS.join(", ")
        ));
    }
    let svg = read_asset(dist, icon, DOC_BYTES)
        .map_err(|e| format!("{id}: cannot read icon '{icon}': {e}"))?;
    match svg_problem(&svg) {
        Some(problem) => Err(format!("{id}: icon '{icon}' {problem}.")),
        None => Ok(()),
    }
}

/// Names an installed extension must prefix with its id.
fn naming_problems(manifest: &Value) -> Vec<Diagnostic> {
    let id = manifest["id"].as_str().unwrap_or_default();
    let prefix = format!("{}_", id.replace('-', "_"));
    let mut found = Vec::new();
    let mut add = |code: &str, message: String, pointer: String| {
        let value = json!({
            "level": "error", "code": code, "message": message, "pointer": pointer,
        });
        found.extend(nerve_contracts::decode::<Diagnostic>(&value));
    };
    for tool in manifest["tools"].as_array().into_iter().flatten() {
        let name = tool["name"].as_str().unwrap_or_default();
        if !name.starts_with(&prefix) {
            let rest = name
                .split_once('_')
                .filter(|(head, _)| {
                    !head.is_empty() && head.chars().all(|c| c.is_ascii_lowercase())
                })
                .map_or(name, |(_, rest)| rest);
            add(
                "tool-name-prefix",
                format!(
                    "The tool '{name}' must start with '{prefix}' (the extension id '{id}', hyphens as underscores). Rename it, for example '{prefix}{rest}'."
                ),
                format!("/tools/{name}"),
            );
        }
    }
    for (kind, _) in manifest["accounts"].as_object().into_iter().flatten() {
        if !kind.starts_with(id) {
            add(
                "account-kind-prefix",
                format!(
                    "The account kind '{kind}' must start with the extension id '{id}'. Rename it, for example '{id}-{kind}'."
                ),
                format!("/accounts/{kind}"),
            );
        }
    }
    let mut used: Vec<&str> = Vec::new();
    for (index, one) in manifest["uses"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
    {
        let platform = one["platform"].as_str().unwrap_or_default();
        if used.contains(&platform) {
            add(
                "platform-use-duplicate",
                format!(
                    "The platform '{platform}' is listed twice under `uses`. Merge the entries."
                ),
                format!("/uses/{index}"),
            );
        }
        used.push(platform);
    }
    for (key, field) in manifest["settings"]["fields"]
        .as_object()
        .into_iter()
        .flatten()
    {
        if field["type"] == "account"
            && let Some(platform) = field["platform"].as_str()
            && !used.contains(&platform)
        {
            add(
                "platform-not-used",
                format!(
                    "The setting '{key}' names the platform '{platform}', which the extension does not list under `uses`. Add {{ platform: \"{platform}\" }} to `uses`."
                ),
                format!("/settings/fields/{key}/platform"),
            );
        }
    }
    found
}

/// Text the model reads has limits.
fn text_problems(manifest: &Value, dist: &Path) -> Vec<String> {
    let mut problems = Vec::new();
    let mut check = |what: String, text: &str, limit: usize| {
        let length = nerve_compat::utf16::len(text);
        if length > limit {
            problems.push(format!(
                "{what} is {length} characters; the limit is {limit}. Shorten it and keep detail in a doc topic."
            ));
        }
    };
    let doc = regex::Regex::new(r"^\s*/\*\*([\s\S]*?)\*/").expect("pattern");
    let joined = regex::Regex::new(r"\s*\n\s*\*?\s*").expect("pattern");
    let text = |value: &Value| value.as_str().unwrap_or_default().to_owned();
    for namespace in manifest["namespaces"].as_array().into_iter().flatten() {
        let at = format!("Namespace '{}'", text(&namespace["id"]));
        check(format!("{at}: summary"), &text(&namespace["summary"]), 200);
        for (index, rule) in namespace["rules"]
            .as_array()
            .into_iter()
            .flatten()
            .enumerate()
        {
            check(format!("{at}: rule {}", index + 1), &text(rule), 300);
        }
        for (path, method) in namespace["methods"].as_object().into_iter().flatten() {
            let signature = text(&method["signature"]);
            let lead = doc.captures(&signature).map_or(String::new(), |c| {
                joined.replace_all(&c[1], " ").trim().to_owned()
            });
            check(
                format!("{at}: the description of method '{path}'"),
                &lead,
                300,
            );
        }
        for topic in namespace["docs"].as_array().into_iter().flatten() {
            let id = text(&topic["id"]);
            check(
                format!("{at}: whenToRead of doc topic '{id}'"),
                &text(&topic["whenToRead"]),
                160,
            );
            if let Ok(body) = read_asset(dist, &text(&topic["file"]), DOC_BYTES) {
                check(format!("{at}: doc topic '{id}'"), &body, 24_000);
            }
        }
    }
    for tool in manifest["tools"].as_array().into_iter().flatten() {
        check(
            format!("Tool '{}': description", text(&tool["name"])),
            &text(&tool["description"]),
            800,
        );
    }
    problems
}

/// Reads one extension folder. `nerve_version` is the running version.
pub(super) fn read_folder(name: &str, folder: &Path, nerve_version: &str) -> Installed {
    let mut result = Installed {
        folder_name: name.to_owned(),
        folder: folder.to_owned(),
        ..Installed::default()
    };
    if let Err(diagnostics) = validate(&mut result, nerve_version) {
        result.diagnostics.extend(diagnostics);
    }
    result
}

fn validate(result: &mut Installed, nerve_version: &str) -> Result<(), Vec<Diagnostic>> {
    let fail = |code: &str, message: String| vec![diagnostic("error", code, message)];
    let name = result.folder_name.clone();
    let letters = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
    let valid = name.len() <= 64
        && name.starts_with(|c: char| c.is_ascii_lowercase())
        && name.chars().all(letters)
        && !name.ends_with('-')
        && !name.contains("--");
    if !valid {
        return Err(fail(
            "invalid-folder-name",
            format!(
                "The folder name '{name}' is not a valid extension id. Use lowercase letters, digits and single hyphens (at most 64 characters), starting with a letter."
            ),
        ));
    }
    if personal::is_personal(&result.folder) {
        personal::check(&result.folder)
            .and_then(|()| personal::definition(&name, &result.folder))
            .map(|definition| result.manifest = Some(definition))
            .map_err(|e| fail("code-unreadable", e))?;
        return Ok(());
    }
    let dist = result.folder.join("dist");
    let path = dist.join("manifest.json");
    let info = path.metadata().map_err(|error| {
        if error.kind() == std::io::ErrorKind::NotFound {
            fail(
                "not-built",
                "This folder has no dist/manifest.json, so it is not built. Ask the agent in the Forge profile to build it (the configure-nerve skill covers it). Nerve never builds or installs an extension itself.".into(),
            )
        } else {
            fail(
                "manifest-unreadable",
                format!("Cannot read dist/manifest.json: {error}"),
            )
        }
    })?;
    if !info.is_file() {
        return Err(fail(
            "manifest-unreadable",
            "dist/manifest.json is not a file.".into(),
        ));
    }
    if info.len() > MANIFEST_BYTES {
        return Err(fail(
            "manifest-too-large",
            "dist/manifest.json is larger than 1024 KB.".into(),
        ));
    }
    let text = read_asset(&dist, "manifest.json", MANIFEST_BYTES)
        .map_err(|e| fail("manifest-unreadable", e))?;
    let json: Value = nerve_compat::json::parse(&text).map_err(|e| {
        fail(
            "manifest-invalid",
            format!("dist/manifest.json is not valid JSON: {e}"),
        )
    })?;
    if let Some(sdk) = json["sdkVersion"].as_str() {
        result.sdk_version = Some(sdk.to_owned());
        result.incompatible = incompatibility(sdk, nerve_version);
        if result.incompatible.is_some() {
            return Ok(());
        }
    }
    if !json["settings"]["migrations"].is_null() {
        return Err(fail(
            "manifest-invalid",
            "dist/manifest.json: settings.migrations: installed extensions cannot declare settings migrations.".into(),
        ));
    }
    if let Err(issues) = nerve_contracts::decode::<InstalledExtensionManifest>(&json) {
        return Err(fail(
            "manifest-invalid",
            format!("dist/manifest.json: {issues}"),
        ));
    }
    let id = json["id"].as_str().unwrap_or_default();
    if id != name {
        return Err(fail(
            "folder-id-mismatch",
            format!("The folder name '{name}' must equal the extension id '{id}'."),
        ));
    }
    let naming = naming_problems(&json);
    if !naming.is_empty() {
        return Err(naming);
    }
    check_icon(id, json["icon"].as_str().unwrap_or_default(), &dist)
        .map_err(|e| fail("icon-invalid", e))?;
    let mut unreadable = Vec::new();
    for namespace in json["namespaces"].as_array().into_iter().flatten() {
        for topic in namespace["docs"].as_array().into_iter().flatten() {
            let file = topic["file"].as_str().unwrap_or_default();
            if let Err(cause) = read_asset(&dist, file, DOC_BYTES) {
                unreadable.push(diagnostic(
                    "error",
                    "doc-unreadable",
                    format!(
                        "{}: doc topic '{}' cannot be read: {cause}",
                        namespace["id"].as_str().unwrap_or_default(),
                        topic["id"].as_str().unwrap_or_default()
                    ),
                ));
            }
        }
    }
    if unreadable.is_empty() {
        unreadable = text_problems(&json, &dist)
            .into_iter()
            .map(|p| diagnostic("error", "agent-text-too-long", p))
            .collect();
    }
    if !unreadable.is_empty() {
        return Err(unreadable);
    }
    result.manifest = Some(json);
    Ok(())
}

/// The folders of extensions under `root`, by name, honouring the root's ignore files.
pub(super) fn folders(root: &Path) -> Vec<(String, PathBuf)> {
    let Ok(entries) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    let mut rules = IgnoreRules::default();
    for name in IGNORE_FILE_NAMES {
        if let Ok(bytes) = std::fs::read(root.join(name)) {
            rules.add(&nerve_compat::text::decode_utf8(&bytes), "");
        }
    }
    let mut found: Vec<(String, PathBuf)> = entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            let path = entry.path();
            // A link is matched as a file, and followed below.
            let ignored = if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                rules.ignores(&format!("{name}/"))
            } else {
                rules.ignores(&name)
            };
            let skipped = name.starts_with('.') || name == "node_modules" || ignored;
            (!skipped && path.is_dir()).then_some((name, path))
        })
        .collect();
    found.sort_by(|a, b| nerve_compat::order::locale_compare(&a.0, &b.0));
    found
}

/// Hash of what an installed extension runs and declares: every file under `dist/`, in a
/// stable order, by relative path and content. A personal extension: all its files.
pub fn hash_content(folder: &Path) -> String {
    fn walk(dir: &Path, root: &Path, files: &mut Vec<String>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let path = entry.path();
            if kind.is_dir() {
                walk(&path, root, files);
            } else if (kind.is_file() || kind.is_symlink())
                && let Ok(relative) = path.strip_prefix(root)
            {
                files.push(relative.to_string_lossy().replace('\\', "/"));
            }
        }
    }
    if personal::is_personal(folder) {
        let files = personal::files(folder).unwrap_or_default();
        return personal::hash(&files);
    }
    let dist = folder.join("dist");
    let mut files = Vec::new();
    walk(&dist, &dist, &mut files);
    files.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
    let mut hash = Sha256::new();
    for file in files {
        let path = dist.join(&file);
        // A link to a directory or a missing target hashes as its name only.
        let content = if path.is_file() {
            std::fs::read(&path).unwrap_or_default()
        } else {
            Vec::new()
        };
        hash.update(format!("{file}\0{}\0", content.len()));
        hash.update(&content);
        hash.update(b"\0");
    }
    hash.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

/// What the bundle registers, read in a throwaway runtime that cannot reach the host.
async fn describe(runtime: &str, bundle: &str, function: &str) -> Result<Value, String> {
    struct NoHost;
    #[async_trait::async_trait]
    impl nerve_sandbox::HostCalls for NoHost {
        async fn call(&self, _: u32, _: String, _: String) -> Result<String, String> {
            let message = "The host is not available while the extension is read.";
            let error = json!({ "name": "ExtensionError", "message": message, "code": "DENIED" });
            Ok(json!({ "ok": false, "error": error }).to_string())
        }
    }
    let limits = SandboxLimits {
        memory_bytes: 32 * 1024 * 1024,
        time_per_invocation: Some(std::time::Duration::from_secs(5)),
        max_result_bytes: 1024 * 1024,
        ..SandboxLimits::default()
    };
    let options = PersistentOptions {
        preludes: vec![runtime.to_owned(), bundle.to_owned()],
        modules: Default::default(),
        limits,
        host: Arc::new(NoHost),
        uncounted_host_methods: Vec::new(),
    };
    let sandbox = PersistentSandbox::open(options, runtime_slots())
        .await
        .map_err(|e| e.message)?;
    let payload = json!({ "op": "describe", "token": "describe", "models": {}, "settings": {} });
    let reply = sandbox.invoke(function, payload.to_string()).await;
    sandbox.dispose();
    let mut reply: Value =
        serde_json::from_str(&reply.map_err(|e| e.message)?).map_err(|e| e.to_string())?;
    if reply["ok"] != true {
        let message = reply["error"]["message"].as_str();
        return Err(message.unwrap_or("Extension code failed.").to_owned());
    }
    Ok(reply["value"].take())
}

/// Where the manifest and the code disagree first.
fn first_difference(manifest: &Value, code: &Value, path: &str) -> Option<String> {
    if manifest == code {
        return None;
    }
    let show = |value: &Value| {
        let text = nerve_compat::json::stringify_value(value);
        if nerve_compat::utf16::len(&text) > 80 {
            format!("{}...", nerve_compat::utf16::truncate(&text, 77))
        } else {
            text
        }
    };
    let at = if path.is_empty() {
        "(definition)"
    } else {
        path
    };
    match (manifest, code) {
        (Value::Array(a), Value::Array(b)) => {
            if a.len() != b.len() {
                return Some(format!(
                    "{at}: manifest.json lists {} entries, the code {}",
                    a.len(),
                    b.len()
                ));
            }
            for (index, (a, b)) in a.iter().zip(b).enumerate() {
                let found = first_difference(a, b, &format!("{path}[{index}]"));
                if found.is_some() {
                    return found;
                }
            }
        }
        (Value::Object(a), Value::Object(b)) => {
            let keys = a.keys().chain(b.keys().filter(|k| !a.contains_key(*k)));
            for key in keys {
                let child = if path.is_empty() {
                    key.clone()
                } else {
                    format!("{path}.{key}")
                };
                match (a.get(key), b.get(key)) {
                    (Some(a), Some(b)) => {
                        let found = first_difference(a, b, &child);
                        if found.is_some() {
                            return found;
                        }
                    }
                    (a, b) => {
                        let side = |v: Option<&Value>| v.map_or("nothing".to_owned(), show);
                        return Some(format!(
                            "{child}: manifest.json says {}, the code says {}",
                            side(a),
                            side(b)
                        ));
                    }
                }
            }
        }
        _ => {}
    }
    Some(format!(
        "{at}: manifest.json says {}, the code says {}",
        show(manifest),
        show(code)
    ))
}

/// The credential code of a loaded extension.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Credentials {
    pub bundle: String,
    pub sha256: String,
    pub operations: Vec<String>,
}

async fn load_credentials(dist: &Path, manifest: &Value) -> Result<Option<Credentials>, String> {
    let wanted = manifest["accounts"]
        .as_object()
        .is_some_and(|kinds| kinds.values().any(|kind| kind["provider"] == "extension"));
    let declared = manifest.get("credentials").filter(|v| !v.is_null());
    let Some(declared) = declared else {
        return if wanted {
            Err("An account kind names provider \"extension\" but the extension ships no dist/credentials.js. Add src/credentials.ts and rebuild.".into())
        } else {
            Ok(None)
        };
    };
    if !wanted {
        return Err("dist/credentials.js is shipped but no account kind names provider \"extension\". Remove src/credentials.ts or set the provider.".into());
    }
    let bundle = read_asset(dist, "credentials.js", BUNDLE_BYTES)
        .map_err(|e| format!("Cannot read dist/credentials.js: {e}"))?;
    let sha256: String = Sha256::digest(bundle.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    if declared["sha256"] != sha256.as_str() {
        return Err("dist/credentials.js does not match the hash in dist/manifest.json. Rebuild the extension.".into());
    }
    const RUNTIME: &str = include_str!("../../assets/credential-runtime.js");
    let value = describe(RUNTIME, &bundle, "__nerveCredentialInvoke")
        .await
        .map_err(|e| format!("dist/credentials.js did not load: {e}"))?;
    let strings = |value: &Value| -> Vec<String> {
        let list = value.as_array().into_iter().flatten();
        list.filter_map(|v| v.as_str().map(str::to_owned)).collect()
    };
    let operations = strings(&value["operations"]);
    let mut listed = strings(&declared["operations"]);
    let mut implemented = operations.clone();
    listed.sort();
    implemented.sort();
    if listed != implemented {
        return Err(format!(
            "dist/credentials.js implements {}, but dist/manifest.json lists {}. Rebuild the extension.",
            operations.join(", "),
            strings(&declared["operations"]).join(", ")
        ));
    }
    Ok(Some(Credentials {
        bundle,
        sha256,
        operations: strings(&declared["operations"]),
    }))
}

/// Loads the code of an extension the user allowed.
pub(super) async fn load(
    installed: &Installed,
    manifest: &Value,
    source: &'static str,
) -> Result<(Extension, Option<Credentials>), String> {
    const RUNTIME: &str = include_str!("../../assets/extension-runtime.js");
    let dist = installed.folder.join("dist");
    let bundle = read_asset(&dist, "backend.js", BUNDLE_BYTES)
        .map_err(|e| format!("Cannot read dist/backend.js: {e}"))?;
    let data = describe(RUNTIME, &bundle, "__nerveExtensionInvoke")
        .await
        .map_err(|e| format!("dist/backend.js did not load: {e}"))?;
    let mut declared: Map<String, Value> = manifest.as_object().cloned().unwrap_or_default();
    for key in ["version", "sdkVersion", "ui", "credentials"] {
        declared.shift_remove(key);
    }
    let declared = Value::Object(declared);
    let mut registered = data;
    if let Some(object) = registered.as_object_mut() {
        object.shift_remove("ui");
    }
    if let Some(difference) = first_difference(&declared, &registered, "") {
        return Err(format!(
            "dist/backend.js registers a different definition than dist/manifest.json ({difference}). Rebuild the extension so both match."
        ));
    }
    let credentials = load_credentials(&dist, manifest).await?;
    let mut docs = BTreeMap::new();
    for namespace in manifest["namespaces"].as_array().into_iter().flatten() {
        for topic in namespace["docs"].as_array().into_iter().flatten() {
            let file = topic["file"].as_str().unwrap_or_default();
            docs.insert(file.to_owned(), read_asset(&dist, file, DOC_BYTES)?);
        }
    }
    let mut extension = Extension::from_data(&declared.to_string(), source, bundle.into(), docs)?;
    if extension.icon.ends_with(".svg") {
        let svg = read_asset(&dist, &extension.icon, DOC_BYTES)?;
        extension.set_icon_file(&svg);
    }
    Ok((extension, credentials))
}

#[cfg(test)]
#[path = "tests/icon.rs"]
mod icon_tests;
