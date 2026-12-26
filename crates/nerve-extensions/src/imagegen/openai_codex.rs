//! OpenAI Codex image generation over the ChatGPT backend. Port of
//! `openai-codex-image-generation.provider.ts`.

use super::CodexAuth;
use crate::host::{ErrorCode, ExtensionError, GeneratedImage, ImageRequest, ImageResponse};
use nerve_compat::{base64, json as compat_json, text, utf16};
use nerve_net::NetworkSettings;
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

pub(super) const PROVIDER: &str = "openai-codex";
pub(super) const MODELS: [(&str, &str); 2] = [
    ("gpt-image-2.5-flare", "GPT Image 2.5 Flare"),
    ("gpt-image-2.5-sunburst", "GPT Image 2.5 Sunburst"),
];

const URL: &str = "https://chatgpt.com/backend-api/codex/images/generations";
const MAX_ERROR_BODY_CHARS: usize = 2_000;
const QUALITIES: [&str; 6] = ["auto", "low", "medium", "high", "xhigh", "max"];
const BACKGROUNDS: [&str; 3] = ["auto", "opaque", "transparent"];
const SIZE_HINT: &str = "size must be \"auto\" or \"<width>x<height>\": multiples of 16, long edge up to 3840, ratio at most 3:1, 655360 to 8294400 pixels (for example \"1536x1024\").";
const SIGN_IN: &str = "OpenAI Codex image generation requires an OAuth connection in Settings.";

pub(super) struct Options {
    quality: String,
    size: String,
    background: String,
}

fn one_of(name: &str, value: &str, allowed: &[&str]) -> Result<String, ExtensionError> {
    if !allowed.contains(&value) {
        return Err(ExtensionError::bad(format!(
            "{name} must be one of: {}.",
            allowed.join(", ")
        )));
    }
    Ok(value.to_owned())
}

/// `auto` or `<width>x<height>`: multiples of 16, long edge up to 3840, ratio up to 3:1,
/// 0.65 to 8.3 megapixels.
pub(super) fn size(size: &str) -> Result<String, ExtensionError> {
    let text = text::trim(size);
    if text == "auto" {
        return Ok(text.to_owned());
    }
    let number = |digits: &str| {
        let all_digits = !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit());
        all_digits.then(|| digits.parse::<u64>().ok()).flatten()
    };
    let valid = text
        .split_once('x')
        .and_then(|(width, height)| Some((number(width)?, number(height)?)))
        .is_some_and(|(width, height)| {
            let (long, short) = (width.max(height), width.min(height));
            short > 0
                && width % 16 == 0
                && height % 16 == 0
                && long <= 3840
                && long <= short * 3
                && (655_360..=8_294_400).contains(&(width * height))
        });
    if !valid {
        return Err(ExtensionError::bad(SIZE_HINT));
    }
    Ok(text.to_owned())
}

/// Validates a request for this backend; absent options are `auto`.
pub(super) fn options(request: &ImageRequest) -> Result<Options, ExtensionError> {
    if !request.inputs.is_empty() {
        return Err(ExtensionError::bad(
            "The openai-codex backend cannot take reference images (inputs). Describe the image in the prompt instead.",
        ));
    }
    let option = |value: &Option<String>| value.clone().unwrap_or_else(|| "auto".to_owned());
    Ok(Options {
        quality: one_of("quality", &option(&request.quality), &QUALITIES)?,
        size: size(&option(&request.size))?,
        background: one_of("background", &option(&request.background), &BACKGROUNDS)?,
    })
}

/// The account of a ChatGPT access token.
fn account_id(token: &str) -> Option<String> {
    let payload = token.split('.').nth(1)?;
    let claims: Value = serde_json::from_slice(&base64::decode(payload)).ok()?;
    let id = claims["https://api.openai.com/auth"]["chatgpt_account_id"].as_str()?;
    (!id.is_empty()).then(|| id.to_owned())
}

fn error_message(status: u16, body: &str) -> String {
    let remote = match serde_json::from_str::<Value>(body) {
        Ok(parsed) => {
            let message = |key: &str| parsed[key].get("message").filter(|m| !m.is_null());
            let found = message("error").or_else(|| message("detail"));
            found
                .and_then(Value::as_str)
                .map(|m| text::trim(m).to_owned())
        }
        Err(_) => Some(utf16::truncate(text::trim(body), MAX_ERROR_BODY_CHARS).to_owned()),
    };
    let remote = remote.filter(|message| !message.is_empty());
    match (status, remote) {
        (401, _) => {
            "ChatGPT rejected the OpenAI Codex OAuth session. Reconnect OpenAI Codex in Settings."
                .to_owned()
        }
        (429, remote) => remote
            .unwrap_or_else(|| "ChatGPT image generation is currently rate limited.".to_owned()),
        (_, Some(remote)) => format!("ChatGPT image generation failed ({status}): {remote}"),
        (_, None) => format!("ChatGPT image generation failed with HTTP {status}."),
    }
}

/// The images of an answer, or why there are none.
fn images(body: &str) -> Result<Vec<GeneratedImage>, ExtensionError> {
    let parsed: Value = serde_json::from_str(body).map_err(|_| {
        ExtensionError::plain("ChatGPT returned an invalid image-generation response.")
    })?;
    let images: Vec<GeneratedImage> = parsed["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|item| {
            let data = base64::decode(item["b64_json"].as_str()?);
            let revised = item["revised_prompt"].as_str().filter(|p| !p.is_empty());
            (!data.is_empty()).then(|| GeneratedImage {
                data,
                revised_prompt: revised.map(str::to_owned),
            })
        })
        .collect();
    if images.is_empty() {
        return Err(ExtensionError::plain(
            "ChatGPT returned no generated image data.",
        ));
    }
    Ok(images)
}

pub(super) async fn generate(
    auth: &dyn CodexAuth,
    network: &NetworkSettings,
    request: &ImageRequest,
    options: Options,
    cancel: &CancellationToken,
) -> Result<ImageResponse, ExtensionError> {
    if !auth.signed_in().await {
        return Err(ExtensionError::plain(SIGN_IN));
    }
    let token = auth
        .access_token(cancel)
        .await
        .map_err(ExtensionError::plain)?
        .ok_or_else(|| ExtensionError::plain(SIGN_IN))?;
    let account = account_id(&token).ok_or_else(|| {
        ExtensionError::plain(
            "Could not determine the ChatGPT account id. Reconnect OpenAI Codex in Settings.",
        )
    })?;
    let model = &request.model.model_id;
    let body = compat_json::stringify_value(&json!({
        "model": model,
        "prompt": request.prompt,
        "quality": options.quality,
        "size": options.size,
        "background": options.background,
        "n": 1,
    }));
    // As `fetch` words it; the cause is not part of the message.
    let failed = |_: reqwest::Error| ExtensionError::plain("fetch failed");
    let client = nerve_net::builder_with(network.clone())
        .map_err(|error| ExtensionError::plain(error.to_string()))?
        .build()
        .map_err(failed)?;
    let send = async {
        let response = client
            .post(URL)
            .header("Authorization", format!("Bearer {token}"))
            .header("ChatGPT-Account-ID", account)
            .header("originator", "codex_cli_rs")
            .header("Content-Type", "application/json")
            .header("Accept", "application/json")
            .body(body)
            .send()
            .await?;
        let status = response.status().as_u16();
        Ok::<_, reqwest::Error>((status, response.text().await?))
    };
    let (status, body) = tokio::select! {
        biased;
        () = cancel.cancelled() => return Err(ExtensionError::plain("This operation was aborted")),
        answer = send => answer.map_err(failed)?,
    };
    if !(200..300).contains(&status) {
        return Err(ExtensionError::plain(error_message(status, &body)));
    }
    Ok(ImageResponse {
        model: format!("{PROVIDER}/{model}").into(),
        images: images(&body)?,
    })
}
