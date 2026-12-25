//! Web Push on this phone: the browser's permission and subscription
//! (`nerve-web/push.js`) on one side, the daemon's copy on the other.

use anyhow::{Context as _, Result, anyhow};
use js_sys::{Array, Function, Promise, Reflect};
use nerve_client::{DaemonTarget, access_request};
use serde_json::{Value, json};
use wasm_bindgen::{JsCast as _, JsValue};
use wasm_bindgen_futures::JsFuture;

use crate::push_status::PushEnvironment;

/// The daemon's side: its key and whether it holds a subscription.
pub struct ServerState {
    pub public_key: String,
    pub subscribed: bool,
}

pub async fn server_state(target: &DaemonTarget) -> Result<ServerState> {
    let state = access_request(target, "GET", "/push", &Value::Null).await?;
    Ok(ServerState {
        public_key: state["publicKey"]
            .as_str()
            .context("the daemon gave no push key")?
            .to_string(),
        subscribed: state["subscribed"] == true,
    })
}

fn module() -> Result<JsValue> {
    let window = web_sys::window().context("no browser window")?;
    let module = Reflect::get(&window, &"nervePush".into()).ok();
    module
        .filter(|module| module.is_object())
        .context("the page has no push support")
}

fn call(name: &str, args: &[&str]) -> Result<JsValue> {
    let module = module()?;
    let function: Function = Reflect::get(&module, &name.into())
        .ok()
        .and_then(|f| f.dyn_into().ok())
        .context("the page has no push support")?;
    let args: Array = args.iter().map(|a| JsValue::from_str(a)).collect();
    function.apply(&module, &args).map_err(|e| anyhow!("{e:?}"))
}

async fn resolve(value: JsValue) -> Result<JsValue> {
    JsFuture::from(Promise::from(value))
        .await
        .map_err(|e| anyhow!("{e:?}"))
}

/// What the browser allows, with the daemon's `subscribed`.
pub fn environment(subscribed: bool) -> PushEnvironment {
    let Ok(value) = call("environment", &[]) else {
        return PushEnvironment::default();
    };
    let get = |key: &str| Reflect::get(&value, &key.into()).ok();
    let flag = |key: &str| get(key).and_then(|v| v.as_bool()).unwrap_or(false);
    let permission = get("permission").and_then(|v| v.as_string());
    PushEnvironment {
        apis: flag("apis"),
        ios: flag("ios"),
        standalone: flag("standalone"),
        denied: permission.as_deref() == Some("denied"),
        granted: permission.as_deref() == Some("granted"),
        subscribed,
    }
}

/// Asks for permission and subscribes. Call it from a tap: the request starts
/// before the first await. `false` when the user refused.
pub fn enable(
    target: DaemonTarget,
    public_key: &str,
) -> impl Future<Output = Result<bool>> + use<> {
    let origin = nerve_client::daemon_origin(&target);
    let started = origin.and_then(|origin| call("subscribe", &[&origin, public_key]));
    async move {
        let subscription = resolve(started?).await?.as_string().unwrap_or_default();
        if subscription.is_empty() {
            return Ok(false);
        }
        let body: Value = serde_json::from_str(&subscription)?;
        access_request(&target, "PUT", "/push/subscription", &body).await?;
        Ok(true)
    }
}

pub async fn disable(target: DaemonTarget) -> Result<()> {
    access_request(&target, "DELETE", "/push/subscription", &Value::Null).await?;
    let origin = nerve_client::daemon_origin(&target)?;
    resolve(call("unsubscribe", &[&origin])?).await?;
    Ok(())
}

pub async fn send_test(target: DaemonTarget) -> Result<()> {
    access_request(&target, "POST", "/push/test", &json!({})).await?;
    Ok(())
}
