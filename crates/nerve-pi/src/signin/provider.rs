//! The sign-in of a model provider: pi runs the flow in the sidecar, its events and
//! questions go to the sign-in flow, and pi stores the credential through the bridge.
//!
//! Port of `AuthManager.loginOAuth` and `SignInService.start`.

use super::service::{SignInError, SignInInteraction, SignInService};
use crate::credentials::ProviderCredentials;
use crate::ports::Notices;
use crate::sidecar::protocol::{ErrorCode, WireError};
use crate::sidecar::{LoginEvent, Sidecar};
use serde_json::{Value, json};
use std::sync::Arc;
use tokio::sync::mpsc;

async fn handle(interaction: &SignInInteraction, event: LoginEvent) {
    let failed = |message| WireError {
        code: ErrorCode::Cancelled,
        message,
    };
    match event {
        LoginEvent::Notify(event) => interaction.notify(&event).await,
        LoginEvent::Prompt {
            prompt,
            reply,
            cancel,
        } => match interaction.prompt(&prompt, cancel).await {
            Ok(answer) => {
                tokio::spawn(async move {
                    let _ = reply.send(answer.await.map_err(failed));
                });
            }
            Err(message) => {
                let _ = reply.send(Err(failed(message)));
            }
        },
    }
}

/// Runs `auth.login` against the interaction until it ends.
async fn run_login(
    sidecar: &Sidecar,
    provider: &str,
    device_id: &str,
    interaction: &SignInInteraction,
) -> Result<(), String> {
    let (events, mut received) = mpsc::unbounded_channel();
    let params = json!({ "provider": provider, "deviceId": device_id });
    let login = sidecar.login(params, events, interaction.cancel.clone());
    tokio::pin!(login);
    let result = loop {
        tokio::select! {
            biased;
            Some(event) = received.recv() => handle(interaction, event).await,
            result = &mut login => break result,
        }
    };
    while let Ok(event) = received.try_recv() {
        handle(interaction, event).await;
    }
    result.map(drop).map_err(|error| error.to_string())
}

/// Starts the OAuth sign-in of a built-in provider and returns its flow.
pub async fn sign_in_provider(
    flows: &SignInService,
    credentials: Arc<ProviderCredentials>,
    notices: Arc<dyn Notices>,
    provider: &str,
) -> Result<Value, SignInError> {
    let snapshot = credentials.catalog().snapshot();
    let known = snapshot
        .providers()
        .iter()
        .find(|known| known.id == provider);
    let Some(known) = known.filter(|known| known.oauth_name.is_some()) else {
        return Err(SignInError {
            status: 404,
            code: "OAUTH_PROVIDER_NOT_FOUND",
            message: "OAuth provider not found.".to_owned(),
            retryable: false,
        });
    };
    let (id, name) = (known.id.clone(), known.name.clone());
    let login = {
        let (id, credentials) = (id.clone(), credentials.clone());
        move |interaction: SignInInteraction| -> crate::ports::PortFuture<'static, _> {
            Box::pin(async move {
                let device_id = credentials
                    .device_id()
                    .await
                    .map_err(|error| error.to_string())?;
                let signing_in = credentials.store().signing_in(&id);
                run_login(credentials.sidecar(), &id, &device_id, &interaction).await?;
                drop(signing_in);
                // pi refreshed the dynamic catalogs; a new account can have other models.
                credentials
                    .reload_catalog()
                    .await
                    .map_err(|error| error.to_string())
            })
        }
    };
    let succeeded = {
        let id = id.clone();
        move |flow: Value| -> crate::ports::PortFuture<'static, ()> {
            Box::pin(async move {
                credentials.signed_in(&id).await;
                let changed = json!({ "provider": id });
                let succeeded = json!({ "provider": id, "flow": flow });
                notices
                    .publish("auth.oauth_login_succeeded", succeeded)
                    .await;
                notices
                    .publish("auth.providers_changed", changed.clone())
                    .await;
                notices.publish("providers.catalog_changed", changed).await;
            })
        }
    };
    flows.start(&id, &name, None, login, succeeded).await
}

#[cfg(test)]
#[path = "tests/provider.rs"]
mod tests;
