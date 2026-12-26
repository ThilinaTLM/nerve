//! Which value of each application setting is in force: command line, then environment, then
//! development default, then saved. Port of `application-configuration.ts`.

use nerve_compat::json::WholeNumber as _;
use std::collections::HashMap;

use nerve_contracts::{ApplicationConfigurationSnapshot, ApplicationSettingsPatch, Settings};
use serde_json::{Value, json};

use super::resources::{HostFacts, recommend};
use crate::error::{ConfigError, Result};
use crate::schema;

const MIN_DAEMON_MAX_OLD_SPACE_MB: u64 = 512;
const MAX_CONCURRENT_MODEL_RUNS: u64 = 32;
const MAX_PARALLEL_TOOLS_PER_RUN: u64 = 16;
const MAX_ACTIVE_PROCESSES: u64 = 256;
const DEFAULT_TRUST_PROXY_PEERS: [&str; 2] = ["127.0.0.1", "::1"];

/// Validates a trust-proxy peer list; the listener's matcher does it.
pub type PeerValidator<'a> = &'a dyn Fn(&[String]) -> std::result::Result<(), String>;

pub struct ResolveOptions<'a> {
    pub settings: &'a Settings,
    pub env: &'a HashMap<String, String>,
    /// Without the program name.
    pub argv: &'a [String],
    pub data_dir: &'a str,
    /// `process.platform` of the reference: `linux`, `darwin` or `win32`.
    pub platform: &'a str,
    pub development: bool,
    pub packaged: Option<bool>,
    pub active: Option<&'a ApplicationConfigurationSnapshot>,
    pub host: HostFacts,
    pub peers: PeerValidator<'a>,
}

/// The values the server starts with.
#[derive(Debug, Clone, PartialEq)]
pub struct StartupValues {
    pub host: String,
    pub port: u16,
    pub allow_remote: bool,
    pub mobile_https: bool,
    pub https_port: u16,
    /// Empty when unset.
    pub public_url: String,
    pub trust_proxy_peers: Vec<String>,
    pub logging_enabled: bool,
    pub performance_enabled: bool,
    pub startup_timeout_ms: u64,
    pub max_old_space_mb: u64,
    pub ozone_platform: String,
    pub font_render_hinting: String,
    pub max_concurrent_model_runs: u64,
    pub max_parallel_tools_per_run: u64,
    pub max_active_processes: u64,
    pub control_work_concurrency: u64,
}

#[derive(Debug, Clone)]
pub struct ResolvedApplication {
    pub snapshot: ApplicationConfigurationSnapshot,
    pub values: StartupValues,
}

struct Selected {
    value: Value,
    source: Value,
    editable: bool,
}

fn from_settings(value: impl Into<Value>) -> Selected {
    Selected {
        value: value.into(),
        source: json!({"kind": "settings"}),
        editable: true,
    }
}

/// The override, command line first, else the saved value.
fn select(
    saved: impl Into<Value>,
    command_line: Option<(Value, &str)>,
    environment: Option<(Value, &str)>,
) -> Selected {
    let over = command_line
        .map(|over| ("command_line", over))
        .or(environment.map(|over| ("environment", over)));
    match over {
        Some((kind, (value, name))) => Selected {
            value,
            source: json!({"kind": kind, "name": name}),
            editable: false,
        },
        None => from_settings(saved),
    }
}

fn command_line_value<'a>(argv: &'a [String], name: &str) -> Option<&'a str> {
    let prefix = format!("{name}=");
    if let Some(inline) = argv.iter().find_map(|arg| arg.strip_prefix(&prefix)) {
        return Some(inline);
    }
    let index = argv.iter().position(|arg| arg == name)?;
    argv.get(index + 1).map(String::as_str)
}

fn quoted(raw: &str) -> String {
    nerve_compat::json::stringify(raw).unwrap_or_default()
}

fn boolean_environment(env: &HashMap<String, String>, name: &str) -> Result<Option<bool>> {
    let Some(raw) = env.get(name) else {
        return Ok(None);
    };
    if nerve_compat::text::trim(raw).is_empty() {
        return Ok(None);
    }
    match raw.to_lowercase().as_str() {
        "1" | "true" => Ok(Some(true)),
        "0" | "false" => Ok(Some(false)),
        _ => Err(ConfigError::msg(format!(
            "Invalid {name}={}. Expected 1, 0, true, or false.",
            quoted(raw)
        ))),
    }
}

fn environment<'a>(env: &'a HashMap<String, String>, name: &str) -> Option<&'a str> {
    let value = nerve_compat::text::trim(env.get(name)?);
    (!value.is_empty()).then_some(value)
}

/// JavaScript's `Number` for the integers this accepts.
fn positive_integer(raw: &str, source: &str, maximum: Option<u64>) -> Result<u64> {
    let text = nerve_compat::text::trim(raw);
    let value = match text.get(..2) {
        Some("0x" | "0X") => u64::from_str_radix(&text[2..], 16).ok(),
        Some("0o" | "0O") => u64::from_str_radix(&text[2..], 8).ok(),
        Some("0b" | "0B") => u64::from_str_radix(&text[2..], 2).ok(),
        _ => text
            .parse::<f64>()
            .ok()
            .filter(|value| value.is_finite() && value.fract() == 0.0 && *value >= 0.0)
            .map(|value| value as u64),
    };
    match value {
        Some(value) if value > 0 && maximum.is_none_or(|maximum| value <= maximum) => Ok(value),
        _ => {
            let range = maximum.map_or("a positive integer".to_owned(), |max| format!("1-{max}"));
            Err(ConfigError::msg(format!(
                "Invalid {source}={}. Expected {range}.",
                quoted(raw)
            )))
        }
    }
}

/// `https://host[:port]` origin only; plain http is accepted for loopback testing.
pub fn validate_public_url(value: &str, source: &str) -> Result<String> {
    let url = url::Url::parse(value).map_err(|_| {
        ConfigError::msg(format!(
            "Invalid {source}={}. Expected a URL such as https://nerve.example.com.",
            quoted(value)
        ))
    })?;
    if url.scheme() != "https" && url.scheme() != "http" {
        return Err(ConfigError::msg(format!(
            "Invalid {source}={}. Expected an http(s) URL.",
            quoted(value)
        )));
    }
    Ok(url.origin().ascii_serialization())
}

fn validate_peers(peers: Vec<String>, source: &str, check: PeerValidator) -> Result<Vec<String>> {
    check(&peers).map_err(|error| ConfigError::msg(format!("Invalid {source}: {error}")))?;
    Ok(peers)
}

/// `section`/`name` of the leaf in the active snapshot.
fn leaf(
    selected: Selected,
    saved: impl Into<Value>,
    restart: &str,
    active: &Value,
    path: (&str, &str),
) -> Value {
    let saved = saved.into();
    let previous = &active["application"][path.0][path.1]["activeValue"];
    let active_value = if previous.is_null() {
        selected.value.clone()
    } else {
        previous.clone()
    };
    let pending = selected.editable
        && selected.source["kind"] != "automatic"
        && restart != "none"
        && active_value != saved;
    json!({
        "activeValue": active_value,
        "savedValue": saved,
        "source": selected.source,
        "editable": selected.editable,
        "restartTarget": restart,
        "pendingRestart": pending,
    })
}

pub fn resolve_application_configuration(
    options: ResolveOptions<'_>,
) -> Result<ResolvedApplication> {
    let env = options.env;
    let argv = options.argv;
    let settings = serde_json::to_value(options.settings)
        .map_err(|error| ConfigError::msg(error.to_string()))?;
    let saved = &settings["application"];
    let network = &saved["network"];
    let recommendation = recommend(options.host);
    let active = match options.active {
        Some(active) => {
            serde_json::to_value(active).map_err(|error| ConfigError::msg(error.to_string()))?
        }
        None => Value::Null,
    };
    let flag = |name: &str| argv.iter().any(|arg| arg == name).then_some(true);

    let allow_remote = select(
        network["allowRemote"].clone(),
        flag("--allow-remote").map(|value| (value.into(), "--allow-remote")),
        boolean_environment(env, "NERVE_ALLOW_REMOTE")?
            .map(|value| (value.into(), "NERVE_ALLOW_REMOTE")),
    );
    let saved_host = network["host"].as_str().unwrap_or_default();
    let implied_host =
        if allow_remote.value == true && (saved_host == "127.0.0.1" || saved_host == "localhost") {
            "0.0.0.0".to_owned()
        } else {
            saved_host.to_owned()
        };
    let host = select(
        implied_host.clone(),
        command_line_value(argv, "--host")
            .filter(|value| !value.is_empty())
            .map(|value| (value.into(), "--host")),
        environment(env, "NERVE_HOST").map(|value| (value.into(), "NERVE_HOST")),
    );

    let port_override = |flag: &'static str, variable: &'static str| -> Result<_> {
        let command_line = match command_line_value(argv, flag).filter(|v| !v.is_empty()) {
            Some(raw) => Some((positive_integer(raw, flag, Some(65_535))?.into(), flag)),
            None => None,
        };
        let env = match environment(env, variable) {
            Some(raw) => Some((
                positive_integer(raw, variable, Some(65_535))?.into(),
                variable,
            )),
            None => None,
        };
        Ok((command_line, env))
    };
    let (cli, from_env) = port_override("--port", "NERVE_PORT")?;
    let port = select(network["port"].clone(), cli, from_env);

    let mobile_https = select(
        network["mobileHttps"].clone(),
        flag("--mobile-https").map(|value| (value.into(), "--mobile-https")),
        boolean_environment(env, "NERVE_MOBILE_HTTPS")?
            .map(|value| (value.into(), "NERVE_MOBILE_HTTPS")),
    );
    let (cli, from_env) = port_override("--https-port", "NERVE_HTTPS_PORT")?;
    let https_port = select(network["httpsPort"].clone(), cli, from_env);

    let saved_public_url = network["publicUrl"].as_str().unwrap_or_default().to_owned();
    let cli = match command_line_value(argv, "--public-url").filter(|v| !v.is_empty()) {
        Some(raw) => Some((
            validate_public_url(raw, "--public-url")?.into(),
            "--public-url",
        )),
        None => None,
    };
    let from_env = match environment(env, "NERVE_PUBLIC_URL") {
        Some(raw) => Some((
            validate_public_url(raw, "NERVE_PUBLIC_URL")?.into(),
            "NERVE_PUBLIC_URL",
        )),
        None => None,
    };
    let public_url = select(saved_public_url.clone(), cli, from_env);

    let saved_peers = match &network["trustProxy"]["peers"] {
        Value::Null => json!(DEFAULT_TRUST_PROXY_PEERS),
        peers => peers.clone(),
    };
    let from_env = match environment(env, "NERVE_TRUST_PROXY_PEERS") {
        Some(raw) => {
            let peers = raw
                .split(',')
                .map(nerve_compat::text::trim)
                .filter(|entry| !entry.is_empty())
                .map(str::to_owned)
                .collect();
            let peers = validate_peers(peers, "NERVE_TRUST_PROXY_PEERS", options.peers)?;
            Some((json!(peers), "NERVE_TRUST_PROXY_PEERS"))
        }
        None => None,
    };
    let trust_peers = select(saved_peers.clone(), None, from_env);

    let logging_enabled = select(
        saved["diagnostics"]["loggingEnabled"].clone(),
        None,
        boolean_environment(env, "NERVE_LOGGING_ENABLED")?
            .map(|value| (value.into(), "NERVE_LOGGING_ENABLED")),
    );
    let env_performance = boolean_environment(env, "NERVE_PERFORMANCE_DIAGNOSTICS")?;
    let saved_performance = saved["diagnostics"]["performanceEnabled"].as_bool();
    let development_default = env_performance.is_none()
        && saved_performance.is_none()
        && (options.development
            || env
                .get("NERVE_DEVELOPMENT_PERFORMANCE_DEFAULT")
                .is_some_and(|value| value == "1"));
    let performance = if development_default {
        Selected {
            value: true.into(),
            source: json!({"kind": "development_default"}),
            editable: true,
        }
    } else {
        select(
            saved_performance.unwrap_or(false),
            None,
            env_performance.map(|value| (value.into(), "NERVE_PERFORMANCE_DIAGNOSTICS")),
        )
    };

    let number_override = |variable: &'static str, maximum: Option<u64>| -> Result<_> {
        Ok(match environment(env, variable) {
            Some(raw) => Some((positive_integer(raw, variable, maximum)?.into(), variable)),
            None => None,
        })
    };
    let startup_timeout = select(
        saved["daemon"]["startupTimeoutMs"].clone(),
        None,
        number_override("NERVE_DAEMON_STARTUP_TIMEOUT_MS", None)?,
    );
    let mut max_old_space = select(
        saved["daemon"]["maxOldSpaceMb"].clone(),
        None,
        number_override("NERVE_DAEMON_MAX_OLD_SPACE_MB", None)?,
    );
    max_old_space.value = max_old_space
        .value
        .whole_u64()
        .unwrap_or_default()
        .max(MIN_DAEMON_MAX_OLD_SPACE_MB)
        .into();

    let mode = saved["resources"]["mode"].clone();
    let limit = |name: &str, recommended: u64, variable: &'static str, maximum: u64| {
        let saved = saved["resources"][name].clone();
        Ok::<_, ConfigError>(match number_override(variable, Some(maximum))? {
            Some(over) => select(saved, None, Some(over)),
            None if mode == "automatic" => Selected {
                value: recommended.into(),
                source: json!({"kind": "automatic"}),
                editable: true,
            },
            None => from_settings(saved),
        })
    };
    let model_runs = limit(
        "maxConcurrentModelRuns",
        recommendation.max_concurrent_model_runs,
        "NERVE_MAX_CONCURRENT_MODEL_RUNS",
        MAX_CONCURRENT_MODEL_RUNS,
    )?;
    let parallel_tools = limit(
        "maxParallelToolsPerRun",
        recommendation.max_parallel_tools_per_run,
        "NERVE_MAX_PARALLEL_TOOLS_PER_RUN",
        MAX_PARALLEL_TOOLS_PER_RUN,
    )?;
    let processes = limit(
        "maxActiveProcesses",
        recommendation.max_active_processes,
        "NERVE_MAX_ACTIVE_PROCESSES",
        MAX_ACTIVE_PROCESSES,
    )?;

    let choice = |variable: &'static str, allowed: &[&str], text: &str| -> Result<_> {
        match environment(env, variable) {
            Some(value) if !allowed.contains(&value) => Err(ConfigError::msg(format!(
                "Invalid {variable}={}. Expected {text}.",
                quoted(value)
            ))),
            value => Ok(value.map(|value| (value.into(), variable))),
        }
    };
    let ozone = select(
        saved["electron"]["ozonePlatform"].clone(),
        None,
        choice(
            "NERVE_ELECTRON_OZONE_PLATFORM",
            &["auto", "x11", "wayland"],
            "auto, x11, or wayland",
        )?,
    );
    let font = select(
        saved["electron"]["fontRenderHinting"].clone(),
        None,
        choice(
            "NERVE_ELECTRON_FONT_RENDER_HINTING",
            &["system", "none", "slight", "medium", "full"],
            "system, none, slight, medium, or full",
        )?,
    );

    let text = |selected: &Selected| selected.value.as_str().unwrap_or_default().to_owned();
    let number = |selected: &Selected| selected.value.whole_u64().unwrap_or_default();
    let values = StartupValues {
        host: text(&host),
        port: number(&port) as u16,
        allow_remote: allow_remote.value == true,
        mobile_https: mobile_https.value == true,
        https_port: number(&https_port) as u16,
        public_url: text(&public_url),
        trust_proxy_peers: trust_peers
            .value
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|peer| peer.as_str().map(str::to_owned))
            .collect(),
        logging_enabled: logging_enabled.value == true,
        performance_enabled: performance.value == true,
        startup_timeout_ms: number(&startup_timeout),
        max_old_space_mb: number(&max_old_space),
        ozone_platform: text(&ozone),
        font_render_hinting: text(&font),
        max_concurrent_model_runs: number(&model_runs),
        max_parallel_tools_per_run: number(&parallel_tools),
        max_active_processes: number(&processes),
        control_work_concurrency: recommendation.control_work_concurrency,
    };

    let performance_saved = saved_performance.map_or(performance.value.clone(), Value::from);
    let saved_of = |section: &str, name: &str| saved[section][name].clone();
    let simple = |value: Value, restart: &str, path: (&str, &str)| {
        leaf(from_settings(value.clone()), value, restart, &active, path)
    };
    let logging = |name: &str| {
        simple(
            settings["logging"][name].clone(),
            "daemon",
            ("diagnostics", name),
        )
    };
    let tunnel = &network["tunnel"];
    let tunnel_enabled = tunnel["enabled"].as_bool().unwrap_or(false);
    let tunnel_port = tunnel["httpsPort"].whole_u64().unwrap_or(443);
    let a = &active;
    let net = |selected, saved: Value, name| leaf(selected, saved, "daemon", a, ("network", name));
    let res = |selected, name: &str| {
        leaf(
            selected,
            saved_of("resources", name),
            "daemon",
            a,
            ("resources", name),
        )
    };
    let effective = |name: &str, value: u64| {
        let previous = a["application"]["resources"][name]["activeValue"].whole_u64();
        previous.unwrap_or(value)
    };
    let effective = json!({
        "maxConcurrentModelRuns": effective("maxConcurrentModelRuns", values.max_concurrent_model_runs),
        "maxParallelToolsPerRun": effective("maxParallelToolsPerRun", values.max_parallel_tools_per_run),
        "maxActiveProcesses": effective("maxActiveProcesses", values.max_active_processes),
    });
    let present = |name: &str| environment(env, name).is_some();
    let proxy = ["HTTPS_PROXY", "https_proxy", "HTTP_PROXY", "http_proxy"]
        .iter()
        .find_map(|name| env.get(*name))
        .is_some_and(|value| !value.is_empty());
    let mut context = json!({
        "dataDir": options.data_dir,
        "dataDirSource": if present("NERVE_HOME") { "environment" } else { "default" },
        "platform": options.platform,
        "webAssetsOverridden": present("NERVE_WEB_DIST"),
        "proxyConfigured": proxy,
        "proxyDebugEnabled": env.get("NERVE_DEBUG_PROXY").is_some_and(|value| value == "1"),
        "resources": {
            "detected": {
                "logicalCpuCount": recommendation.logical_cpu_count,
                "effectiveCpuCount": recommendation.effective_cpu_count,
                "totalMemoryMb": recommendation.total_memory_mb,
            },
            "recommended": {
                "maxConcurrentModelRuns": recommendation.max_concurrent_model_runs,
                "maxParallelToolsPerRun": recommendation.max_parallel_tools_per_run,
                "maxActiveProcesses": recommendation.max_active_processes,
            },
            "effective": effective,
            "controlWorkConcurrency": recommendation.control_work_concurrency,
        },
    });
    if let Some(packaged) = options.packaged {
        context["packaged"] = packaged.into();
    }
    let resource_mode = leaf(
        from_settings(mode.clone()),
        mode.clone(),
        "daemon",
        a,
        ("resources", "mode"),
    );
    let snapshot = json!({
        "application": {
            "network": {
                "host": net(host, implied_host.into(), "host"),
                "port": net(port, network["port"].clone(), "port"),
                "allowRemote": net(allow_remote, network["allowRemote"].clone(), "allowRemote"),
                "mobileHttps": net(mobile_https, network["mobileHttps"].clone(), "mobileHttps"),
                "httpsPort": net(https_port, network["httpsPort"].clone(), "httpsPort"),
                "publicUrl": net(public_url, saved_public_url.into(), "publicUrl"),
                "trustProxyPeers": net(trust_peers, saved_peers, "trustProxyPeers"),
                // The tunnel applies on save, so its active value is the saved one.
                "tunnelEnabled": leaf(from_settings(tunnel_enabled), tunnel_enabled, "none", &Value::Null, ("network", "tunnelEnabled")),
                "tunnelHttpsPort": leaf(from_settings(tunnel_port), tunnel_port, "none", &Value::Null, ("network", "tunnelHttpsPort")),
            },
            "diagnostics": {
                "loggingEnabled": leaf(logging_enabled, saved_of("diagnostics", "loggingEnabled"), "daemon", a, ("diagnostics", "loggingEnabled")),
                "performanceEnabled": leaf(performance, performance_saved, "daemon", a, ("diagnostics", "performanceEnabled")),
                "level": logging("level"),
                "retentionDays": logging("retentionDays"),
                "maxBufferedLogs": logging("maxBufferedLogs"),
            },
            "daemon": {
                "startupTimeoutMs": leaf(startup_timeout, saved_of("daemon", "startupTimeoutMs"), "desktop", a, ("daemon", "startupTimeoutMs")),
                "maxOldSpaceMb": leaf(max_old_space, saved_of("daemon", "maxOldSpaceMb"), "daemon", a, ("daemon", "maxOldSpaceMb")),
            },
            "resources": {
                "mode": resource_mode,
                "maxConcurrentModelRuns": res(model_runs, "maxConcurrentModelRuns"),
                "maxParallelToolsPerRun": res(parallel_tools, "maxParallelToolsPerRun"),
                "maxActiveProcesses": res(processes, "maxActiveProcesses"),
            },
            "electron": {
                "ozonePlatform": leaf(ozone, saved_of("electron", "ozonePlatform"), "desktop", a, ("electron", "ozonePlatform")),
                "fontRenderHinting": leaf(font, saved_of("electron", "fontRenderHinting"), "desktop", a, ("electron", "fontRenderHinting")),
            },
        },
        "context": context,
    });
    Ok(ResolvedApplication {
        snapshot: schema::decode(&snapshot)?,
        values,
    })
}

/// Editing a setting that a flag or variable overrides would have no effect.
pub fn assert_application_editable(
    snapshot: &ApplicationConfigurationSnapshot,
    patch: &ApplicationSettingsPatch,
    peers: PeerValidator<'_>,
) -> Result<()> {
    let failed = |error: serde_json::Error| ConfigError::msg(error.to_string());
    let snapshot = serde_json::to_value(snapshot).map_err(failed)?;
    let patch = serde_json::to_value(patch).map_err(failed)?;
    if let Some(url) = patch["network"]["publicUrl"]
        .as_str()
        .filter(|url| !url.is_empty())
    {
        validate_public_url(url, "network.publicUrl")?;
    }
    if let Some(list) = patch["network"]["trustProxy"]["peers"].as_array() {
        let list = list
            .iter()
            .filter_map(|peer| peer.as_str().map(str::to_owned))
            .collect();
        validate_peers(list, "network.trustProxy.peers", peers)?;
    }
    const CHECKS: [(&str, &str, &str); 17] = [
        ("network", "host", "host"),
        ("network", "port", "port"),
        ("network", "allowRemote", "allowRemote"),
        ("network", "mobileHttps", "mobileHttps"),
        ("network", "httpsPort", "httpsPort"),
        ("network", "publicUrl", "publicUrl"),
        ("network", "trustProxy", "trustProxyPeers"),
        ("diagnostics", "loggingEnabled", "loggingEnabled"),
        ("diagnostics", "performanceEnabled", "performanceEnabled"),
        ("daemon", "startupTimeoutMs", "startupTimeoutMs"),
        ("daemon", "maxOldSpaceMb", "maxOldSpaceMb"),
        ("resources", "mode", "mode"),
        (
            "resources",
            "maxConcurrentModelRuns",
            "maxConcurrentModelRuns",
        ),
        (
            "resources",
            "maxParallelToolsPerRun",
            "maxParallelToolsPerRun",
        ),
        ("resources", "maxActiveProcesses", "maxActiveProcesses"),
        ("electron", "ozonePlatform", "ozonePlatform"),
        ("electron", "fontRenderHinting", "fontRenderHinting"),
    ];
    for (section, field, name) in CHECKS {
        if patch[section].get(field).is_none() {
            continue;
        }
        let setting = &snapshot["application"][section][name];
        if setting["editable"] == true {
            continue;
        }
        let source = &setting["source"];
        let by = source["name"]
            .as_str()
            .or(source["kind"].as_str())
            .unwrap_or_default();
        return Err(ConfigError::msg(format!(
            "This setting is controlled by {by}. Unset that override before changing it."
        )));
    }
    Ok(())
}

#[cfg(test)]
#[path = "tests/application.rs"]
mod tests;
