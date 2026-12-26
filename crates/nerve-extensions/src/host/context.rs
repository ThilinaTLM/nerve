//! The host side of an extension's `ctx`: every method the sandbox may call. Port of
//! `tools/src/extension-host/{runtime,sandbox-adapter}.ts`.

use nerve_compat::json::WholeNumber as _;
use super::definition::Extension;
use super::error::{ErrorCode, ExtensionError};
use super::ports::{AccountSelection, HostPorts};
use super::store::Scope;
use super::{http, models, wire};
use crate::quick::{
    HostErrorCode, NestedRequest, OperationCheck, RunEnv, SdkError, check_declared_risk,
};
use crate::runtime::{WebServices, artifacts};
use crate::script::MethodRisk;
use nerve_contracts::AccountKind;
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

/// Largest file `artifacts.info` accepts.
const MAX_STREAMED_FILE_BYTES: u64 = 100 * 1024 * 1024;

/// Receives `ctx.progress`; false when the section is not live.
pub type Progress = Arc<dyn Fn(&str, &str) -> bool + Send + Sync>;

/// The method or tool an invocation serves, for `ctx.authorize`.
#[derive(Clone, Debug)]
pub struct CallName {
    pub name: String,
    pub risk: MethodRisk,
}

pub(crate) struct Context {
    pub(crate) extension: Arc<Extension>,
    pub(crate) ports: HostPorts,
    pub(crate) env: Arc<RunEnv>,
    pub(crate) web: WebServices,
    pub(crate) progress: Progress,
    /// Workspace files a passed check let the run read.
    pub(crate) authorized_reads: Arc<Mutex<HashSet<PathBuf>>>,
}

impl From<SdkError> for ExtensionError {
    fn from(error: SdkError) -> Self {
        let code = ErrorCode::parse(error.code.as_str());
        Self {
            code,
            message: error.message,
            fix: None,
        }
    }
}

impl From<ExtensionError> for SdkError {
    fn from(error: ExtensionError) -> Self {
        // As the reference reads a thrown value: anything without a known code is the
        // call's fault.
        let code = error
            .code
            .and_then(|code| {
                HostErrorCode::ALL
                    .into_iter()
                    .find(|known| known.as_str() == code.as_str())
            })
            .unwrap_or(HostErrorCode::BadRequest);
        let message = match &error.fix {
            Some(fix) => format!("{} {fix}", error.message),
            None => error.message,
        };
        SdkError::new(code, message)
    }
}

fn text<'a>(value: &'a Value, what: &str) -> Result<&'a str, ExtensionError> {
    value
        .as_str()
        .ok_or_else(|| ExtensionError::bad(format!("{what} must be a string.")))
}

fn record<'a>(value: &'a Value, what: &str) -> Result<&'a Value, ExtensionError> {
    if value.is_object() {
        Ok(value)
    } else {
        Err(ExtensionError::bad(format!("{what} must be an object.")))
    }
}

fn if_revision(options: &Value) -> Result<Option<u64>, ExtensionError> {
    if options.is_null() {
        return Ok(None);
    }
    let value = &record(options, "options")?["ifRevision"];
    match value {
        Value::Null => Ok(None),
        _ => value
            .whole_u64()
            .map(Some)
            .ok_or_else(|| ExtensionError::bad("ifRevision must be a non-negative integer.")),
    }
}

impl Context {
    pub(crate) fn settings(&self) -> Map<String, Value> {
        (self.ports.settings)(&self.extension.id)
    }

    fn field(&self, key: &str) -> Value {
        let field = self.extension.settings.fields.get(key);
        field
            .and_then(|field| serde_json::to_value(field).ok())
            .unwrap_or_default()
    }

    fn platform_kinds(&self, platform: &str) -> Vec<AccountKind> {
        let mut all: BTreeMap<String, AccountKind> = self
            .ports
            .accounts
            .platform_kinds(platform)
            .into_iter()
            .map(|kind| (kind.kind.clone(), kind))
            .collect();
        for kind in &self.extension.accounts {
            all.insert(kind.kind.clone(), kind.clone());
        }
        all.into_values().collect()
    }

    /// The account kinds an account setting may hold.
    pub(crate) fn kinds_of_field(&self, key: &str) -> Vec<String> {
        let field = self.field(key);
        if field["type"] != "account" {
            return Vec::new();
        }
        let Some(platform) = field["platform"].as_str() else {
            return match &field["kind"] {
                Value::String(kind) => vec![kind.clone()],
                Value::Array(kinds) => kinds
                    .iter()
                    .filter_map(|k| k.as_str().map(str::to_owned))
                    .collect(),
                _ => Vec::new(),
            };
        };
        let Some(use_) = self.extension.uses.iter().find(|u| u.platform == platform) else {
            return Vec::new();
        };
        let kinds = self.platform_kinds(platform);
        super::kinds_for_use(&kinds, use_)
            .into_iter()
            .map(|kind| kind.kind.clone())
            .collect()
    }

    /// A kind by name and the origins the extension's use narrows it to.
    pub(crate) fn account_kind(&self, id: &str) -> Option<(AccountKind, Option<Vec<String>>)> {
        if let Some(own) = self.extension.accounts.iter().find(|k| k.kind == id) {
            return Some((own.clone(), None));
        }
        self.extension.uses.iter().find_map(|use_| {
            let kinds = self.platform_kinds(&use_.platform);
            let found = super::kinds_for_use(&kinds, use_)
                .into_iter()
                .find(|k| k.kind == id)?;
            Some((found.clone(), use_.origins.clone()))
        })
    }

    pub(crate) async fn selected(&self, key: &str) -> Option<Value> {
        let settings = self.settings();
        let id = settings.get(key)?.as_str().filter(|id| !id.is_empty())?;
        let selection = AccountSelection {
            extension_id: &self.extension.id,
            field: key,
        };
        for kind in self.kinds_of_field(key) {
            if let Some(account) = self.ports.accounts.get(&kind, id, selection).await {
                return Some(account);
            }
        }
        None
    }

    pub(crate) async fn all_selected(&self) -> Vec<Value> {
        let keys: Vec<String> = self
            .extension
            .settings
            .fields
            .iter()
            .map(|(key, _)| key.to_string())
            .filter(|key| self.field(key)["type"] == "account")
            .collect();
        let mut all = Vec::new();
        for key in keys {
            all.extend(self.selected(&key).await);
        }
        all
    }

    /// The file a handle names; a workspace file only when a check let the run read it.
    fn file(&self, handle: &Value) -> Result<artifacts::FileRef, ExtensionError> {
        let file = artifacts::parse_handle(Some(handle), &self.env)?;
        let reads = self.authorized_reads.lock().expect("reads");
        if file.artifact.is_none() && !reads.contains(&file.path) {
            return Err(ExtensionError::denied(format!(
                "{}: reading this file was not authorized for the call; declare it in authorize() as a read.",
                file.handle
            )));
        }
        Ok(file)
    }

    async fn stat(&self, file: &artifacts::FileRef, limit: u64) -> Result<u64, ExtensionError> {
        let info = match tokio::fs::metadata(&file.path).await {
            Ok(info) => info,
            Err(_) => return Err(artifacts::missing(file).await.into()),
        };
        if !info.is_file() {
            return Err(ExtensionError::bad(format!(
                "Not a regular file: {}",
                file.handle
            )));
        }
        if info.len() > limit {
            return Err(ExtensionError::bad(format!(
                "{} is {}; the limit is {}. Split or compress it.",
                file.handle,
                nerve_compat::number::format_byte_size(info.len()),
                nerve_compat::number::format_byte_size(limit)
            )));
        }
        Ok(info.len())
    }

    /// An image for a model: the same read, with advice that fits images.
    pub(crate) async fn read_image(
        &self,
        handle: &Value,
        limit: u64,
    ) -> Result<Vec<u8>, ExtensionError> {
        self.read_handle(handle, limit).await.map_err(|mut error| {
            error.message = error
                .message
                .replace("Split or compress it.", "Use a smaller image.");
            error
        })
    }

    pub(crate) async fn read_handle(
        &self,
        handle: &Value,
        limit: u64,
    ) -> Result<Vec<u8>, ExtensionError> {
        let file = self.file(handle)?;
        self.stat(&file, limit).await?;
        tokio::fs::read(&file.path)
            .await
            .map_err(|e| ExtensionError::plain(e.to_string()))
    }

    pub(crate) async fn fresh_name(
        &self,
        base: &str,
        extension: &str,
    ) -> Result<String, ExtensionError> {
        Ok(artifacts::fresh_name(&self.env, base, extension).await?)
    }

    /// Writes an artifact and answers its `ArtifactRef`.
    pub(crate) async fn write_artifact(
        &self,
        name: &str,
        bytes: &[u8],
        media_type: Option<&str>,
    ) -> Result<Value, ExtensionError> {
        let name = artifacts::assert_name(Some(&Value::from(name)))?;
        let handle = artifacts::write(&self.env, &name, bytes).await?;
        let media_type = self.env.set_media_type(&handle, media_type);
        Ok(json!({
            "handle": handle,
            "name": name,
            "bytes": bytes.len(),
            "mediaType": media_type,
        }))
    }

    async fn info(&self, handle: &Value) -> Result<Value, ExtensionError> {
        let file = self.file(handle)?;
        let bytes = self.stat(&file, MAX_STREAMED_FILE_BYTES).await?;
        let media = artifacts::media_type_for(&file.path.to_string_lossy());
        let mut info = json!({
            "handle": handle,
            "name": file_name(&file),
            "bytes": bytes,
            "mediaType": media,
        });
        if bytes <= artifacts::MAX_FILE_BYTES
            && matches!(media, "image/png" | "image/jpeg")
            && let Ok(data) = tokio::fs::read(&file.path).await
            && let Ok(image) = nerve_media::image::image_info(&data)
        {
            info["width"] = image.width.into();
            info["height"] = image.height.into();
        }
        Ok(info)
    }

    fn store(&self) -> Result<(&super::store::ExtensionStore, Scope<'_>), ExtensionError> {
        let Some((store, project)) = &self.ports.store else {
            let mut error = ExtensionError::bad("No project is open.");
            error.fix =
                Some("Use ctx.store only in a conversation that belongs to a project.".into());
            return Err(error);
        };
        let scope = Scope {
            extension_id: &self.extension.id,
            project_id: project,
        };
        Ok((store, scope))
    }

    /// `ctx.authorize` inside a method call.
    async fn authorize(
        &self,
        check: &Value,
        call: Option<&CallName>,
    ) -> Result<(), ExtensionError> {
        let Some(call) = call else {
            return Err(ExtensionError::denied(
                "ctx.authorize is only available inside a method call.",
            ));
        };
        let targets = check["targets"].as_array().into_iter().flatten();
        let check = OperationCheck {
            operation: check["operation"].as_str().unwrap_or(&call.name).to_owned(),
            targets: targets
                .map(|t| {
                    let value = t.get("value").unwrap_or(t);
                    value.as_str().unwrap_or_default().to_owned()
                })
                .collect(),
            risk: serde_json::from_value(check["risk"].clone()).unwrap_or(call.risk),
            summary: String::new(),
        };
        let nested = crate::quick::NestedCheck::Operation(check.clone());
        check_declared_risk(&call.name, call.risk, std::slice::from_ref(&nested))
            .map_err(ExtensionError::bad)?;
        let Some(authorizer) = self.env.host.ports.authorizer() else {
            return Err(ExtensionError::denied(
                "Nested authorization is unavailable; refusing to run SDK calls.",
            ));
        };
        let request = NestedRequest::Operation {
            operation: check.operation,
            targets: check.targets,
            risk: check.risk,
        };
        Ok(authorizer.authorize(request).await?)
    }

    fn report(&self, method: &str, entry: String) {
        self.env.change(|changes| match method {
            "report.created" => changes.created.push(entry),
            "report.updated" => changes.updated.push(entry),
            "report.deleted" => changes.deleted.push(entry),
            _ => changes.notes.push(entry),
        });
    }

    /// Answers one host method; the answer is in the wire format.
    pub(crate) async fn serve(
        &self,
        method: &str,
        args: &[Value],
        call: Option<&CallName>,
    ) -> Result<Value, ExtensionError> {
        let arg = |index: usize| args.get(index).unwrap_or(&Value::Null);
        let null = Value::Null;
        Ok(match method {
            "accounts.selected" => {
                let selected = self.selected(text(arg(0), "field")?).await;
                selected.unwrap_or(null)
            }
            "http.request" => http::request(self, record(arg(0), "request")?).await?,
            "artifacts.write" => {
                let name = text(arg(0), "name")?;
                let data = wire::as_bytes(arg(1))
                    .unwrap_or_else(|| arg(1).as_str().unwrap_or_default().as_bytes().to_vec());
                let media = match arg(2) {
                    Value::Null => None,
                    value => Some(text(value, "mediaType")?),
                };
                self.write_artifact(name, &data, media).await?
            }
            "artifacts.read" => {
                text(arg(0), "handle")?;
                let file = self.file(arg(0))?;
                let bytes = artifacts::read_ref(&file).await?;
                let media = artifacts::media_type_for(&file.path.to_string_lossy());
                models::file(&bytes, media, &file_name(&file))
            }
            "artifacts.info" => {
                text(arg(0), "handle")?;
                self.info(arg(0)).await?
            }
            "artifacts.freshName" => {
                let base = text(arg(0), "base")?;
                let extension = text(arg(1), "extension")?;
                self.fresh_name(base, extension).await?.into()
            }
            "text.htmlToMarkdown" => {
                let html = text(arg(0), "html")?.to_owned();
                let converted = self.web.html.convert(html, &self.env.cancel).await;
                converted
                    .map_err(|e| ExtensionError::plain(e.to_string()))?
                    .into()
            }
            "store.get" => {
                let key = text(arg(0), "key")?;
                let (store, scope) = self.store()?;
                store.get(scope, key).await?.unwrap_or(null)
            }
            "store.set" => {
                let key = text(arg(0), "key")?;
                let expected = if_revision(arg(2))?;
                let (store, scope) = self.store()?;
                if args.len() < 2 {
                    return Err(ExtensionError::bad("The value is not JSON."));
                }
                let revision = store.set(scope, key, arg(1), expected).await?;
                json!({ "revision": revision })
            }
            "store.delete" => {
                let key = text(arg(0), "key")?;
                let expected = if_revision(arg(1))?;
                let (store, scope) = self.store()?;
                store.delete(scope, key, expected).await?;
                null
            }
            "store.keys" => {
                let prefix = match arg(0) {
                    Value::Null => "",
                    options => match &record(options, "options")?["prefix"] {
                        Value::Null => "",
                        prefix => text(prefix, "prefix")?,
                    },
                };
                let (store, scope) = self.store()?;
                Value::Array(store.keys(scope, prefix).await?)
            }
            "authorize" => {
                self.authorize(record(arg(0), "check")?, call).await?;
                null
            }
            "models.image.generate" => {
                let services = models::Services::new(self, "image")?;
                services.generate(record(arg(0), "request")?).await?
            }
            "models.vision.explain" => {
                let services = models::Services::new(self, "vision")?;
                services.explain(record(arg(0), "request")?).await?
            }
            "models.text.complete" => {
                let services = models::Services::new(self, "text")?;
                services.complete(record(arg(0), "request")?).await?
            }
            "models.image.ready" | "models.vision.ready" | "models.text.ready" => {
                let kind = method.split('.').nth(1).unwrap_or_default();
                let services = models::Services::new(self, kind)?;
                services.ready(kind, arg(0)).await.into()
            }
            "models.defaultModel" => {
                let services = models::Services::new(self, "defaultModel")?;
                services.default_model().await?
            }
            "progress" => {
                let section = text(arg(0), "section")?;
                if !(self.progress)(section, text(arg(1), "chunk")?) {
                    tracing::warn!(
                        extension = %self.extension.id,
                        "ctx.progress: '{section}' is not a live section of the running tool; ignored."
                    );
                }
                null
            }
            "report.created" | "report.updated" | "report.deleted" => {
                self.report(method, text(arg(0), "entry")?.to_owned());
                null
            }
            "report.note" => {
                self.report(method, text(arg(0), "text")?.to_owned());
                null
            }
            "log.debug" => {
                let message = text(arg(0), "message")?;
                tracing::debug!(extension = %self.extension.id, data = %arg(1), "{message}");
                null
            }
            "log.warn" => {
                let message = text(arg(0), "message")?;
                tracing::warn!(extension = %self.extension.id, data = %arg(1), "{message}");
                null
            }
            _ => {
                return Err(ExtensionError::denied(format!(
                    "Unknown host method {method}."
                )));
            }
        })
    }
}

fn file_name(file: &artifacts::FileRef) -> String {
    file.artifact.clone().unwrap_or_else(|| {
        let name = file.path.file_name().unwrap_or_default();
        name.to_string_lossy().into_owned()
    })
}

#[cfg(test)]
#[path = "tests/context.rs"]
mod tests;
