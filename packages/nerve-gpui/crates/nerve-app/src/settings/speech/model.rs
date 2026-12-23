//! What the voice pages say and allow (the web's `dictation-settings.ts`,
//! `read-aloud-settings.ts` and `pack-display.ts`). Packs and models are the
//! daemon's JSON.

use serde_json::{Value, json};

/// (id, name, what sets it apart)
pub const CHATGPT_MODELS: [(&str, &str, &str); 3] = [
    (
        "gpt-transcribe",
        "GPT Transcribe",
        "Uses your language and vocabulary hints directly.",
    ),
    ("gpt-4o-transcribe", "GPT-4o Transcribe", "Accurate."),
    (
        "gpt-4o-mini-transcribe",
        "GPT-4o mini Transcribe",
        "Faster and cheaper.",
    ),
];

pub const SPEEDS: [f64; 7] = [0.5, 0.75, 1., 1.25, 1.5, 1.75, 2.];

pub fn text<'a>(value: &'a Value, key: &str) -> &'a str {
    value[key].as_str().unwrap_or_default()
}

/// `103 MB`, `1.2 GB`, `512 KB`.
pub fn bytes(count: u64) -> String {
    let count = count as f64;
    if count >= 1e9 {
        format!("{:.1} GB", count / 1e9)
    } else if count >= 1e6 {
        format!("{} MB", (count / 1e6).round())
    } else {
        format!("{} KB", (count / 1e3).round().max(1.))
    }
}

fn total_download(pack: &Value) -> u64 {
    let own = pack["downloadBytes"].as_u64().unwrap_or(0);
    pack["totalDownloadBytes"].as_u64().unwrap_or(0).max(own)
}

/// How far a download is, from 0 to 1.
pub fn progress(pack: &Value) -> Option<f32> {
    let total = total_download(pack);
    (pack["status"] == "downloading" && total > 0)
        .then(|| (pack["receivedBytes"].as_u64().unwrap_or(0) as f32 / total as f32).min(1.))
}

fn downloading_line(pack: &Value) -> String {
    let total = total_download(pack);
    let received = pack["receivedBytes"].as_u64().unwrap_or(0).min(total);
    format!("Downloading · {} of {}", bytes(received), bytes(total))
}

fn download_size(pack: &Value, runtime: &str) -> String {
    let own = pack["downloadBytes"].as_u64().unwrap_or(0);
    let total = total_download(pack);
    if total > own {
        format!("{} with {runtime}", bytes(total))
    } else {
        bytes(own)
    }
}

fn join<const N: usize>(parts: [Option<String>; N]) -> String {
    parts
        .into_iter()
        .flatten()
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join(" · ")
}

pub fn of_kind<'a>(packs: &'a [Value], kind: &'a str) -> impl Iterator<Item = &'a Value> {
    packs.iter().filter(move |p| p["kind"] == kind)
}

pub fn pack<'a>(packs: &'a [Value], id: &str) -> Option<&'a Value> {
    packs.iter().find(|p| p["id"] == id)
}

/// A local model's name: the title without its trailing "(…)".
pub fn local_name(pack: &Value) -> String {
    let title = text(pack, "title");
    match title.rfind(" (") {
        Some(at) if title.ends_with(')') => title[..at].to_string(),
        _ => title.to_string(),
    }
}

/// A local dictation model's status line.
pub fn local_summary(pack: &Value) -> String {
    let id = text(pack, "id");
    let detail = match id {
        "parakeet-tdt-110m-en" => Some("Small and fast"),
        "parakeet-tdt-0.6b-v3" => Some("Most accurate"),
        _ => None,
    };
    let memory = match id {
        "parakeet-tdt-110m-en" => Some("~0.7 GB RAM while loaded"),
        "parakeet-tdt-0.6b-v3" => Some("~1.6 GB RAM while loaded"),
        _ => None,
    };
    let license = Some(text(pack, "license").to_string());
    match text(pack, "status") {
        "installed" => join([
            Some(match pack["diskBytes"].as_u64() {
                Some(disk) => format!("Installed · {}", bytes(disk)),
                None => "Installed".into(),
            }),
            memory.map(Into::into),
            license,
        ]),
        "downloading" => downloading_line(pack),
        "unsupported" => "Not available for this computer's system".into(),
        _ => join([
            detail.map(Into::into),
            Some(download_size(pack, "the runtime")),
            memory.map(Into::into),
            license,
        ]),
    }
}

/// The speech model row's status line.
pub fn speech_summary(pack: &Value) -> String {
    let license = Some(text(pack, "license").to_string());
    match text(pack, "status") {
        "installed" => join([
            Some(match pack["diskBytes"].as_u64() {
                Some(disk) => format!("Installed · {} on disk", bytes(disk)),
                None => "Installed".into(),
            }),
            license,
        ]),
        "downloading" => downloading_line(pack),
        "unsupported" => "Not available for this computer's system.".into(),
        _ => join([Some(download_size(pack, "the speech runtime")), license]),
    }
}

/// Where the model comes from: a short name and the address.
pub fn source(pack: &Value) -> Option<(String, String)> {
    let source = text(pack, "source");
    if source.is_empty() {
        return None;
    }
    let url = if source.contains("://") {
        source.to_string()
    } else {
        format!("https://{source}")
    };
    let host = url
        .split("://")
        .nth(1)
        .and_then(|rest| rest.split('/').next())
        .unwrap_or(source)
        .trim_start_matches("www.");
    let label = if host == "huggingface.co" {
        "Hugging Face"
    } else {
        host
    };
    Some((label.to_string(), url))
}

pub fn language_name(code: &str) -> String {
    const NAMES: [(&str, &str); 32] = [
        ("ar", "Arabic"),
        ("bg", "Bulgarian"),
        ("cs", "Czech"),
        ("da", "Danish"),
        ("de", "German"),
        ("el", "Greek"),
        ("en", "English"),
        ("es", "Spanish"),
        ("et", "Estonian"),
        ("fi", "Finnish"),
        ("fr", "French"),
        ("hi", "Hindi"),
        ("hr", "Croatian"),
        ("hu", "Hungarian"),
        ("it", "Italian"),
        ("ja", "Japanese"),
        ("ko", "Korean"),
        ("lt", "Lithuanian"),
        ("lv", "Latvian"),
        ("mt", "Maltese"),
        ("nl", "Dutch"),
        ("pl", "Polish"),
        ("pt", "Portuguese"),
        ("ro", "Romanian"),
        ("ru", "Russian"),
        ("sk", "Slovak"),
        ("sl", "Slovenian"),
        ("sv", "Swedish"),
        ("tr", "Turkish"),
        ("uk", "Ukrainian"),
        ("yue", "Cantonese"),
        ("zh", "Chinese"),
    ];
    let base = code.split('-').next().unwrap_or(code);
    match NAMES.iter().find(|(c, _)| *c == base) {
        Some((_, name)) if base == code => name.to_string(),
        Some((_, name)) => format!("{name} ({code})"),
        None => code.to_string(),
    }
}

fn languages(pack: &Value) -> Vec<&str> {
    pack["languages"]
        .as_array()
        .map(|list| list.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default()
}

/// `English`, or `25 languages`.
pub fn languages_label(pack: &Value) -> Option<String> {
    match languages(pack).as_slice() {
        [] => None,
        [one] => Some(language_name(one)),
        many => Some(format!("{} languages", many.len())),
    }
}

/// Chosen languages the local model does not transcribe.
pub fn uncovered(chosen: &[String], pack: Option<&Value>) -> Vec<String> {
    let covered = pack.map(languages).unwrap_or_default();
    if covered.is_empty() {
        return Vec::new();
    }
    chosen
        .iter()
        .filter(|l| !covered.contains(&l.split('-').next().unwrap_or_default()))
        .cloned()
        .collect()
}

fn lines(typed: &str) -> impl Iterator<Item = &str> {
    typed.lines().map(str::trim).filter(|l| !l.is_empty())
}

fn language_code(code: &str) -> bool {
    let mut parts = code.split('-');
    let letters = |p: &str, range: std::ops::RangeInclusive<usize>| {
        range.contains(&p.len()) && p.bytes().all(|b| b.is_ascii_lowercase())
    };
    parts.next().is_some_and(|p| letters(p, 2..=3))
        && parts.next().is_none_or(|p| letters(p, 2..=2))
        && parts.next().is_none()
}

pub fn parse_languages(typed: &str) -> Result<Vec<String>, String> {
    let mut values: Vec<String> = Vec::new();
    for line in lines(typed) {
        let code = line.to_lowercase();
        if !values.contains(&code) {
            values.push(code);
        }
    }
    if values.len() > 10 {
        return Err("Enter no more than 10 expected languages.".into());
    }
    match values.iter().find(|code| !language_code(code)) {
        Some(bad) => Err(format!(
            "“{bad}” is not an ISO-style language code such as en, yue, or zh-tw."
        )),
        None => Ok(values),
    }
}

pub fn parse_vocabulary(typed: &str) -> Result<Vec<String>, String> {
    let mut values: Vec<String> = Vec::new();
    for term in lines(typed) {
        if !values
            .iter()
            .any(|v| v.to_lowercase() == term.to_lowercase())
        {
            values.push(term.to_string());
        }
    }
    if values.len() > 50 {
        return Err("Enter no more than 50 vocabulary terms.".into());
    }
    if values
        .iter()
        .any(|t| t.chars().count() > 100 || t.contains(['<', '>']))
    {
        return Err(
            "Vocabulary terms must be 100 characters or fewer and cannot contain < or >.".into(),
        );
    }
    Ok(values)
}

// ---------- dictation ----------

/// The model dictation uses: the setting, or what Automatic resolves to now.
pub fn effective_model<'a>(setting: &'a Value, status: &'a Value) -> Option<&'a Value> {
    Some(setting)
        .filter(|v| v.is_object())
        .or_else(|| Some(&status["dictation"]["model"]).filter(|v| v.is_object()))
}

pub fn chatgpt(id: &str) -> Value {
    json!({ "provider": "chatgpt", "id": id })
}

pub fn local(pack: &str) -> Value {
    json!({ "provider": "local", "pack": pack })
}

fn model_name(model: &Value, packs: &[Value]) -> String {
    if model["provider"] == "chatgpt" {
        let id = text(model, "id");
        return CHATGPT_MODELS
            .iter()
            .find(|m| m.0 == id)
            .map_or(id, |m| m.1)
            .to_string();
    }
    let id = text(model, "pack");
    pack(packs, id).map_or_else(|| id.to_string(), local_name)
}

pub fn automatic_summary(setting: &Value, status: &Value, packs: &[Value]) -> String {
    let resolved = &status["dictation"]["model"];
    if resolved.is_object() && setting.is_null() {
        format!("Uses {} now", model_name(resolved, packs))
    } else {
        "Picks the best model you can use".into()
    }
}

pub fn local_pack<'a>(model: Option<&Value>, packs: &'a [Value]) -> Option<&'a Value> {
    let model = model.filter(|m| m["provider"] == "local")?;
    pack(packs, text(model, "pack"))
}

/// The header switch: (shown on, disabled).
pub fn dictation_switch(
    enabled: bool,
    model: Option<&Value>,
    packs: &[Value],
    chatgpt_connected: bool,
) -> (bool, bool) {
    let local = local_pack(model, packs);
    let usable = model.is_some_and(|m| {
        if m["provider"] == "chatgpt" {
            chatgpt_connected
        } else {
            local.is_some_and(|p| p["status"] == "installed")
        }
    });
    let downloading = local.is_some_and(|p| p["status"] == "downloading");
    let on = enabled && (usable || downloading);
    (on, !on && !usable)
}

pub enum Notice<'a> {
    Connect,
    Download(&'a Value),
    Unsupported(String),
}

/// Why the model in effect cannot be used yet.
pub fn dictation_notice<'a>(
    model: Option<&Value>,
    packs: &'a [Value],
    chatgpt_connected: Option<bool>,
) -> Option<Notice<'a>> {
    if model?["provider"] == "chatgpt" {
        return (chatgpt_connected == Some(false)).then_some(Notice::Connect);
    }
    let pack = local_pack(model, packs)?;
    match text(pack, "status") {
        "not_installed" | "failed" => Some(Notice::Download(pack)),
        "unsupported" => Some(Notice::Unsupported(format!(
            "{} is not available for this computer's system. Choose another model.",
            local_name(pack)
        ))),
        _ => None,
    }
}

pub fn languages_hint(model: Option<&Value>) -> &'static str {
    match model {
        Some(m) if m["provider"] == "local" => {
            "Local models recognize the language by themselves; these codes only check that the model covers them."
        }
        Some(m) if m["id"] == "gpt-transcribe" => {
            "GPT Transcribe takes these as language hints, so audio that mixes languages works too."
        }
        _ => "ChatGPT models receive these codes as part of their prompt.",
    }
}

pub fn vocabulary_hint(model: Option<&Value>) -> &'static str {
    match model {
        Some(m) if m["provider"] == "local" => {
            "After transcribing, words that nearly match a term are replaced by it. Add only terms you use."
        }
        Some(m) if m["id"] == "gpt-transcribe" => {
            "GPT Transcribe takes these as keyword hints. Add only terms you use: strong hints can make it hear words you did not say."
        }
        _ => {
            "ChatGPT models receive these terms as preferred spellings in their prompt. Add only terms you use: strong hints can make it hear words you did not say."
        }
    }
}

pub fn engine_line(engine: &Value) -> String {
    match engine["state"].as_str() {
        Some("idle") => "Not loaded · loads when you dictate".into(),
        Some("loading") => "Loading model…".into(),
        Some("ready") => "Loaded · unloads after 5 idle minutes".into(),
        Some("failed") => failed_line(engine),
        _ => "Checking…".into(),
    }
}

fn failed_line(status: &Value) -> String {
    match status["reason"].as_str() {
        Some(reason) => format!("Could not load the model: {reason}"),
        None => "Could not load the model.".into(),
    }
}

// ---------- read aloud ----------

pub fn speech_line(status: &Value) -> String {
    match status["state"].as_str() {
        Some("not_loaded") => "Not loaded · loads when a reply is read".into(),
        Some("loading") => "Loading model…".into(),
        Some("ready") => "Loaded · unloads after 5 idle minutes".into(),
        Some("failed") => failed_line(status),
        Some("unavailable") => status["reason"]
            .as_str()
            .unwrap_or("Not available.")
            .to_string(),
        _ => "Checking…".into(),
    }
}

/// The speech model the page manages: the engine's, else the first installed,
/// else the first.
pub fn speech_pack<'a>(speech: &Value, packs: &'a [Value]) -> Option<&'a Value> {
    let models = || of_kind(packs, "speech-model");
    models()
        .find(|p| p["id"] == speech["engine"]["pack"])
        .or_else(|| models().find(|p| p["status"] == "installed"))
        .or_else(|| models().next())
}

/// The engine setting after the catalog changed; `None` leaves it as it is.
pub fn engine_after_change(engine: &Value, packs: &[Value]) -> Option<Value> {
    let models: Vec<&Value> = of_kind(packs, "speech-model").collect();
    if models.is_empty() {
        return None;
    }
    let current = models.iter().find(|p| p["id"] == engine["pack"]);
    if current.is_some_and(|p| p["status"] == "installed" || p["status"] == "downloading") {
        return None;
    }
    let next = models
        .iter()
        .find(|p| p["status"] == "installed")
        .map_or(Value::Null, |p| json!({ "kind": "local", "pack": p["id"] }));
    (next["pack"] != engine["pack"]).then_some(next)
}

/// (voice id, name, language and gender), grouped by language in pack order.
pub fn voice_choices(pack: Option<&Value>) -> Vec<(String, String, String)> {
    let Some(voices) = pack.and_then(|p| p["voices"].as_array()) else {
        return Vec::new();
    };
    let mut groups: Vec<&str> = Vec::new();
    for voice in voices {
        if !groups.contains(&text(voice, "language")) {
            groups.push(text(voice, "language"));
        }
    }
    groups
        .into_iter()
        .flat_map(|language| {
            let mut group: Vec<&Value> = voices
                .iter()
                .filter(|v| v["language"] == language)
                .collect();
            group.sort_by_key(|v| text(v, "label").to_lowercase());
            let name = match language {
                "en-US" => "American English",
                "en-GB" => "British English",
                other => other,
            };
            group.into_iter().map(move |v| {
                (
                    text(v, "id").to_string(),
                    text(v, "label").to_string(),
                    join([Some(name.to_string()), v["gender"].as_str().map(Into::into)])
                        .replace(" · ", ", "),
                )
            })
        })
        .collect()
}

/// The voice reading uses: the setting when the pack has it, else its default.
pub fn effective_voice(speech: &Value, pack: Option<&Value>) -> Option<String> {
    let choices = voice_choices(pack);
    let has = |id: &str| choices.iter().any(|c| c.0 == id);
    speech["voice"]
        .as_str()
        .filter(|id| has(id))
        .or_else(|| pack.and_then(|p| p["defaultVoice"].as_str()))
        .map(Into::into)
        .or_else(|| choices.first().map(|c| c.0.clone()))
}

#[cfg(test)]
#[path = "tests/model.rs"]
mod tests;
