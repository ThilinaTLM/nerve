#[allow(unused_imports)]
use crate::*;
use nerve_contracts_derive::Contract;
use serde::{Deserialize, Serialize};

string_enum!(SettingsConfigurationSourceKind {
    Settings = "settings",
    Environment = "environment",
    CommandLine = "command_line",
    DevelopmentDefault = "development_default",
    Automatic = "automatic",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct SettingsConfigurationSource {
    pub kind: SettingsConfigurationSourceKind,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub name: ::std::option::Option<::std::string::String>,
}

string_enum!(RestartTarget {
    None = "none",
    Daemon = "daemon",
    Desktop = "desktop",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ApplicationConfigurationSnapshotApplicationNetworkHost {
    #[serde(rename = "activeValue")]
    pub active_value: ::std::string::String,
    #[serde(rename = "savedValue")]
    pub saved_value: ::std::string::String,
    pub source: SettingsConfigurationSource,
    pub editable: bool,
    #[serde(rename = "restartTarget")]
    pub restart_target: RestartTarget,
    #[serde(rename = "pendingRestart")]
    pub pending_restart: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct ApplicationConfigurationSnapshotApplicationNetworkPort {
    #[serde(rename = "activeValue", serialize_with = "crate::num::f64")]
    pub active_value: f64,
    #[serde(rename = "savedValue", serialize_with = "crate::num::f64")]
    pub saved_value: f64,
    pub source: SettingsConfigurationSource,
    pub editable: bool,
    #[serde(rename = "restartTarget")]
    pub restart_target: RestartTarget,
    #[serde(rename = "pendingRestart")]
    pub pending_restart: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ApplicationConfigurationSnapshotApplicationNetworkAllowRemote {
    #[serde(rename = "activeValue")]
    pub active_value: bool,
    #[serde(rename = "savedValue")]
    pub saved_value: bool,
    pub source: SettingsConfigurationSource,
    pub editable: bool,
    #[serde(rename = "restartTarget")]
    pub restart_target: RestartTarget,
    #[serde(rename = "pendingRestart")]
    pub pending_restart: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ApplicationConfigurationSnapshotApplicationNetworkMobileHttps {
    #[serde(rename = "activeValue")]
    pub active_value: bool,
    #[serde(rename = "savedValue")]
    pub saved_value: bool,
    pub source: SettingsConfigurationSource,
    pub editable: bool,
    #[serde(rename = "restartTarget")]
    pub restart_target: RestartTarget,
    #[serde(rename = "pendingRestart")]
    pub pending_restart: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct ApplicationConfigurationSnapshotApplicationNetworkHttpsPort {
    #[serde(rename = "activeValue", serialize_with = "crate::num::f64")]
    pub active_value: f64,
    #[serde(rename = "savedValue", serialize_with = "crate::num::f64")]
    pub saved_value: f64,
    pub source: SettingsConfigurationSource,
    pub editable: bool,
    #[serde(rename = "restartTarget")]
    pub restart_target: RestartTarget,
    #[serde(rename = "pendingRestart")]
    pub pending_restart: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ApplicationConfigurationSnapshotApplicationNetworkPublicUrl {
    #[serde(rename = "activeValue")]
    pub active_value: ::std::string::String,
    #[serde(rename = "savedValue")]
    pub saved_value: ::std::string::String,
    pub source: SettingsConfigurationSource,
    pub editable: bool,
    #[serde(rename = "restartTarget")]
    pub restart_target: RestartTarget,
    #[serde(rename = "pendingRestart")]
    pub pending_restart: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ApplicationConfigurationSnapshotApplicationNetworkTrustProxyPeers {
    #[serde(rename = "activeValue")]
    pub active_value: ::std::vec::Vec<::std::string::String>,
    #[serde(rename = "savedValue")]
    pub saved_value: ::std::vec::Vec<::std::string::String>,
    pub source: SettingsConfigurationSource,
    pub editable: bool,
    #[serde(rename = "restartTarget")]
    pub restart_target: RestartTarget,
    #[serde(rename = "pendingRestart")]
    pub pending_restart: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ApplicationConfigurationSnapshotApplicationNetworkTunnelEnabled {
    #[serde(rename = "activeValue")]
    pub active_value: bool,
    #[serde(rename = "savedValue")]
    pub saved_value: bool,
    pub source: SettingsConfigurationSource,
    pub editable: bool,
    #[serde(rename = "restartTarget")]
    pub restart_target: RestartTarget,
    #[serde(rename = "pendingRestart")]
    pub pending_restart: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ApplicationConfigurationSnapshotApplicationNetworkTunnelHttpsPort {
    #[serde(rename = "activeValue")]
    pub active_value: TunnelHttpsPort,
    #[serde(rename = "savedValue")]
    pub saved_value: TunnelHttpsPort,
    pub source: SettingsConfigurationSource,
    pub editable: bool,
    #[serde(rename = "restartTarget")]
    pub restart_target: RestartTarget,
    #[serde(rename = "pendingRestart")]
    pub pending_restart: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct ApplicationConfigurationSnapshotApplicationNetwork {
    pub host: ApplicationConfigurationSnapshotApplicationNetworkHost,
    pub port: ApplicationConfigurationSnapshotApplicationNetworkPort,
    #[serde(rename = "allowRemote")]
    pub allow_remote: ApplicationConfigurationSnapshotApplicationNetworkAllowRemote,
    #[serde(rename = "mobileHttps")]
    pub mobile_https: ApplicationConfigurationSnapshotApplicationNetworkMobileHttps,
    #[serde(rename = "httpsPort")]
    pub https_port: ApplicationConfigurationSnapshotApplicationNetworkHttpsPort,
    #[serde(rename = "publicUrl")]
    pub public_url: ApplicationConfigurationSnapshotApplicationNetworkPublicUrl,
    #[serde(rename = "trustProxyPeers")]
    pub trust_proxy_peers: ApplicationConfigurationSnapshotApplicationNetworkTrustProxyPeers,
    #[serde(rename = "tunnelEnabled")]
    pub tunnel_enabled: ApplicationConfigurationSnapshotApplicationNetworkTunnelEnabled,
    #[serde(rename = "tunnelHttpsPort")]
    pub tunnel_https_port: ApplicationConfigurationSnapshotApplicationNetworkTunnelHttpsPort,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ApplicationConfigurationSnapshotApplicationDiagnosticsLoggingEnabled {
    #[serde(rename = "activeValue")]
    pub active_value: bool,
    #[serde(rename = "savedValue")]
    pub saved_value: bool,
    pub source: SettingsConfigurationSource,
    pub editable: bool,
    #[serde(rename = "restartTarget")]
    pub restart_target: RestartTarget,
    #[serde(rename = "pendingRestart")]
    pub pending_restart: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ApplicationConfigurationSnapshotApplicationDiagnosticsPerformanceEnabled {
    #[serde(rename = "activeValue")]
    pub active_value: bool,
    #[serde(rename = "savedValue")]
    pub saved_value: bool,
    pub source: SettingsConfigurationSource,
    pub editable: bool,
    #[serde(rename = "restartTarget")]
    pub restart_target: RestartTarget,
    #[serde(rename = "pendingRestart")]
    pub pending_restart: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ApplicationConfigurationSnapshotApplicationDiagnosticsLevel {
    #[serde(rename = "activeValue")]
    pub active_value: ApplicationLogLevel,
    #[serde(rename = "savedValue")]
    pub saved_value: ApplicationLogLevel,
    pub source: SettingsConfigurationSource,
    pub editable: bool,
    #[serde(rename = "restartTarget")]
    pub restart_target: RestartTarget,
    #[serde(rename = "pendingRestart")]
    pub pending_restart: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct ApplicationConfigurationSnapshotApplicationDiagnosticsRetentionDays {
    #[serde(rename = "activeValue", serialize_with = "crate::num::f64")]
    pub active_value: f64,
    #[serde(rename = "savedValue", serialize_with = "crate::num::f64")]
    pub saved_value: f64,
    pub source: SettingsConfigurationSource,
    pub editable: bool,
    #[serde(rename = "restartTarget")]
    pub restart_target: RestartTarget,
    #[serde(rename = "pendingRestart")]
    pub pending_restart: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct ApplicationConfigurationSnapshotApplicationDiagnosticsMaxBufferedLogs {
    #[serde(rename = "activeValue", serialize_with = "crate::num::f64")]
    pub active_value: f64,
    #[serde(rename = "savedValue", serialize_with = "crate::num::f64")]
    pub saved_value: f64,
    pub source: SettingsConfigurationSource,
    pub editable: bool,
    #[serde(rename = "restartTarget")]
    pub restart_target: RestartTarget,
    #[serde(rename = "pendingRestart")]
    pub pending_restart: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct ApplicationConfigurationSnapshotApplicationDiagnostics {
    #[serde(rename = "loggingEnabled")]
    pub logging_enabled: ApplicationConfigurationSnapshotApplicationDiagnosticsLoggingEnabled,
    #[serde(rename = "performanceEnabled")]
    pub performance_enabled:
        ApplicationConfigurationSnapshotApplicationDiagnosticsPerformanceEnabled,
    pub level: ApplicationConfigurationSnapshotApplicationDiagnosticsLevel,
    #[serde(rename = "retentionDays")]
    pub retention_days: ApplicationConfigurationSnapshotApplicationDiagnosticsRetentionDays,
    #[serde(rename = "maxBufferedLogs")]
    pub max_buffered_logs: ApplicationConfigurationSnapshotApplicationDiagnosticsMaxBufferedLogs,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct ApplicationConfigurationSnapshotApplicationDaemonStartupTimeoutMs {
    #[serde(rename = "activeValue", serialize_with = "crate::num::f64")]
    pub active_value: f64,
    #[serde(rename = "savedValue", serialize_with = "crate::num::f64")]
    pub saved_value: f64,
    pub source: SettingsConfigurationSource,
    pub editable: bool,
    #[serde(rename = "restartTarget")]
    pub restart_target: RestartTarget,
    #[serde(rename = "pendingRestart")]
    pub pending_restart: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct ApplicationConfigurationSnapshotApplicationDaemonMaxOldSpaceMb {
    #[serde(rename = "activeValue", serialize_with = "crate::num::f64")]
    pub active_value: f64,
    #[serde(rename = "savedValue", serialize_with = "crate::num::f64")]
    pub saved_value: f64,
    pub source: SettingsConfigurationSource,
    pub editable: bool,
    #[serde(rename = "restartTarget")]
    pub restart_target: RestartTarget,
    #[serde(rename = "pendingRestart")]
    pub pending_restart: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct ApplicationConfigurationSnapshotApplicationDaemon {
    #[serde(rename = "startupTimeoutMs")]
    pub startup_timeout_ms: ApplicationConfigurationSnapshotApplicationDaemonStartupTimeoutMs,
    #[serde(rename = "maxOldSpaceMb")]
    pub max_old_space_mb: ApplicationConfigurationSnapshotApplicationDaemonMaxOldSpaceMb,
}

string_enum!(ResourcePolicyMode {
    Automatic = "automatic",
    Manual = "manual",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ApplicationConfigurationSnapshotApplicationResourcesMode {
    #[serde(rename = "activeValue")]
    pub active_value: ResourcePolicyMode,
    #[serde(rename = "savedValue")]
    pub saved_value: ResourcePolicyMode,
    pub source: SettingsConfigurationSource,
    pub editable: bool,
    #[serde(rename = "restartTarget")]
    pub restart_target: RestartTarget,
    #[serde(rename = "pendingRestart")]
    pub pending_restart: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct ApplicationConfigurationSnapshotApplicationResourcesMaxConcurrentModelRuns {
    #[serde(rename = "activeValue", serialize_with = "crate::num::f64")]
    pub active_value: f64,
    #[serde(rename = "savedValue", serialize_with = "crate::num::f64")]
    pub saved_value: f64,
    pub source: SettingsConfigurationSource,
    pub editable: bool,
    #[serde(rename = "restartTarget")]
    pub restart_target: RestartTarget,
    #[serde(rename = "pendingRestart")]
    pub pending_restart: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct ApplicationConfigurationSnapshotApplicationResourcesMaxParallelToolsPerRun {
    #[serde(rename = "activeValue", serialize_with = "crate::num::f64")]
    pub active_value: f64,
    #[serde(rename = "savedValue", serialize_with = "crate::num::f64")]
    pub saved_value: f64,
    pub source: SettingsConfigurationSource,
    pub editable: bool,
    #[serde(rename = "restartTarget")]
    pub restart_target: RestartTarget,
    #[serde(rename = "pendingRestart")]
    pub pending_restart: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct ApplicationConfigurationSnapshotApplicationResourcesMaxActiveProcesses {
    #[serde(rename = "activeValue", serialize_with = "crate::num::f64")]
    pub active_value: f64,
    #[serde(rename = "savedValue", serialize_with = "crate::num::f64")]
    pub saved_value: f64,
    pub source: SettingsConfigurationSource,
    pub editable: bool,
    #[serde(rename = "restartTarget")]
    pub restart_target: RestartTarget,
    #[serde(rename = "pendingRestart")]
    pub pending_restart: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct ApplicationConfigurationSnapshotApplicationResources {
    pub mode: ApplicationConfigurationSnapshotApplicationResourcesMode,
    #[serde(rename = "maxConcurrentModelRuns")]
    pub max_concurrent_model_runs:
        ApplicationConfigurationSnapshotApplicationResourcesMaxConcurrentModelRuns,
    #[serde(rename = "maxParallelToolsPerRun")]
    pub max_parallel_tools_per_run:
        ApplicationConfigurationSnapshotApplicationResourcesMaxParallelToolsPerRun,
    #[serde(rename = "maxActiveProcesses")]
    pub max_active_processes:
        ApplicationConfigurationSnapshotApplicationResourcesMaxActiveProcesses,
}

string_enum!(ElectronOzonePlatform {
    Auto = "auto",
    X11 = "x11",
    Wayland = "wayland",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ApplicationConfigurationSnapshotApplicationElectronOzonePlatform {
    #[serde(rename = "activeValue")]
    pub active_value: ElectronOzonePlatform,
    #[serde(rename = "savedValue")]
    pub saved_value: ElectronOzonePlatform,
    pub source: SettingsConfigurationSource,
    pub editable: bool,
    #[serde(rename = "restartTarget")]
    pub restart_target: RestartTarget,
    #[serde(rename = "pendingRestart")]
    pub pending_restart: bool,
}

string_enum!(ElectronFontRenderHinting {
    System = "system",
    None = "none",
    Slight = "slight",
    Medium = "medium",
    Full = "full",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ApplicationConfigurationSnapshotApplicationElectronFontRenderHinting {
    #[serde(rename = "activeValue")]
    pub active_value: ElectronFontRenderHinting,
    #[serde(rename = "savedValue")]
    pub saved_value: ElectronFontRenderHinting,
    pub source: SettingsConfigurationSource,
    pub editable: bool,
    #[serde(rename = "restartTarget")]
    pub restart_target: RestartTarget,
    #[serde(rename = "pendingRestart")]
    pub pending_restart: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ApplicationConfigurationSnapshotApplicationElectron {
    #[serde(rename = "ozonePlatform")]
    pub ozone_platform: ApplicationConfigurationSnapshotApplicationElectronOzonePlatform,
    #[serde(rename = "fontRenderHinting")]
    pub font_render_hinting: ApplicationConfigurationSnapshotApplicationElectronFontRenderHinting,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct ApplicationConfigurationSnapshotApplication {
    pub network: ApplicationConfigurationSnapshotApplicationNetwork,
    pub diagnostics: ApplicationConfigurationSnapshotApplicationDiagnostics,
    pub daemon: ApplicationConfigurationSnapshotApplicationDaemon,
    pub resources: ApplicationConfigurationSnapshotApplicationResources,
    pub electron: ApplicationConfigurationSnapshotApplicationElectron,
}

string_enum!(ApplicationConfigurationSnapshotContextDataDirSource {
    Default = "default",
    Environment = "environment",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct DetectedResourceCapacity {
    #[contract(int, range(gt = 0))]
    #[serde(rename = "logicalCpuCount")]
    pub logical_cpu_count: u64,
    #[contract(int, range(gt = 0))]
    #[serde(rename = "effectiveCpuCount")]
    pub effective_cpu_count: u64,
    #[contract(int, range(gt = 0))]
    #[serde(rename = "totalMemoryMb")]
    pub total_memory_mb: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ResourceLimits {
    #[contract(int, range(min = 1, max = 32))]
    #[serde(rename = "maxConcurrentModelRuns")]
    pub max_concurrent_model_runs: u64,
    #[contract(int, range(min = 1, max = 16))]
    #[serde(rename = "maxParallelToolsPerRun")]
    pub max_parallel_tools_per_run: u64,
    #[contract(int, range(min = 1, max = 256))]
    #[serde(rename = "maxActiveProcesses")]
    pub max_active_processes: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ApplicationConfigurationSnapshotContextResources {
    pub detected: DetectedResourceCapacity,
    pub recommended: ResourceLimits,
    pub effective: ResourceLimits,
    #[contract(int, range(gt = 0))]
    #[serde(rename = "controlWorkConcurrency")]
    pub control_work_concurrency: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ApplicationConfigurationSnapshotContext {
    #[serde(rename = "dataDir")]
    pub data_dir: ::std::string::String,
    #[serde(rename = "dataDirSource")]
    pub data_dir_source: ApplicationConfigurationSnapshotContextDataDirSource,
    pub platform: ::std::string::String,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub packaged: ::std::option::Option<bool>,
    #[serde(rename = "webAssetsOverridden")]
    pub web_assets_overridden: bool,
    #[serde(rename = "proxyConfigured")]
    pub proxy_configured: bool,
    #[serde(rename = "proxyDebugEnabled")]
    pub proxy_debug_enabled: bool,
    pub resources: ApplicationConfigurationSnapshotContextResources,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct ApplicationConfigurationSnapshot {
    pub application: ApplicationConfigurationSnapshotApplication,
    pub context: ApplicationConfigurationSnapshotContext,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
pub struct TrustProxy {
    #[contract(each(trim, len(min = 1)))]
    pub peers: ::std::vec::Vec<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct TunnelSettings {
    #[serde(default)]
    pub enabled: bool,
    #[serde(rename = "httpsPort", default = "crate::defaults::d13")]
    pub https_port: TunnelHttpsPort,
    #[contract(int, range(min = 1, max = 65535))]
    #[serde(
        rename = "listenerPort",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub listener_port: ::std::option::Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ApplicationSettingsNetwork {
    #[contract(trim, len(min = 1))]
    #[serde(default = "crate::defaults::d10")]
    pub host: ::std::string::String,
    #[contract(int, range(min = 1, max = 65535))]
    #[serde(default = "crate::defaults::d11")]
    pub port: u64,
    #[serde(rename = "allowRemote", default)]
    pub allow_remote: bool,
    #[serde(rename = "mobileHttps", default)]
    pub mobile_https: bool,
    #[contract(int, range(min = 1, max = 65535))]
    #[serde(rename = "httpsPort", default = "crate::defaults::d12")]
    pub https_port: u64,
    #[contract(trim, url)]
    #[serde(
        rename = "publicUrl",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub public_url: ::std::option::Option<::std::string::String>,
    #[serde(
        rename = "trustProxy",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub trust_proxy: ::std::option::Option<TrustProxy>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub tunnel: ::std::option::Option<TunnelSettings>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ApplicationSettingsDiagnostics {
    #[serde(rename = "loggingEnabled", default)]
    pub logging_enabled: bool,
    #[serde(
        rename = "performanceEnabled",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub performance_enabled: ::std::option::Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ApplicationSettingsDaemon {
    #[contract(int, range(gt = 0))]
    #[serde(rename = "startupTimeoutMs", default = "crate::defaults::d14")]
    pub startup_timeout_ms: u64,
    #[contract(int, range(gt = 0))]
    #[serde(rename = "maxOldSpaceMb", default = "crate::defaults::d15")]
    pub max_old_space_mb: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ApplicationSettingsResources {
    #[serde(default = "crate::defaults::d16")]
    pub mode: ResourcePolicyMode,
    #[contract(int, range(min = 1, max = 32))]
    #[serde(rename = "maxConcurrentModelRuns")]
    pub max_concurrent_model_runs: u64,
    #[contract(int, range(min = 1, max = 16))]
    #[serde(rename = "maxParallelToolsPerRun")]
    pub max_parallel_tools_per_run: u64,
    #[contract(int, range(min = 1, max = 256))]
    #[serde(rename = "maxActiveProcesses")]
    pub max_active_processes: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ApplicationSettingsElectron {
    #[serde(rename = "ozonePlatform", default = "crate::defaults::d18")]
    pub ozone_platform: ElectronOzonePlatform,
    #[serde(rename = "fontRenderHinting", default = "crate::defaults::d19")]
    pub font_render_hinting: ElectronFontRenderHinting,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ApplicationSettings {
    pub network: ApplicationSettingsNetwork,
    pub diagnostics: ApplicationSettingsDiagnostics,
    pub daemon: ApplicationSettingsDaemon,
    #[serde(default = "crate::defaults::d17")]
    pub resources: ApplicationSettingsResources,
    pub electron: ApplicationSettingsElectron,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct SettingsUi {
    #[contract(int, range(min = -8, max = 8))]
    #[serde(rename = "zoomLevel")]
    pub zoom_level: i64,
}

string_enum!(HeaderType {
    Auto = "auto",
    Linux = "linux",
    Windows = "windows",
    Macos = "macos",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct SettingsDesktop {
    #[serde(rename = "closeToTray")]
    pub close_to_tray: bool,
    #[serde(rename = "headerType")]
    pub header_type: HeaderType,
}

string_enum!(NotificationTone {
    None = "none",
    Bell = "bell",
    Chime = "chime",
    Click = "click",
    Pop = "pop",
    Success = "success",
    Alert = "alert",
    Ping = "ping",
    Pulse = "pulse",
    Ripple = "ripple",
    Sparkle = "sparkle",
    Knock = "knock",
    Signal = "signal",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct SettingsNotificationsEvents {
    pub question: NotificationTone,
    #[serde(rename = "planReview")]
    pub plan_review: NotificationTone,
    pub approval: NotificationTone,
    pub completed: NotificationTone,
    pub failed: NotificationTone,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct SettingsNotifications {
    #[serde(rename = "systemEnabled")]
    pub system_enabled: bool,
    #[serde(rename = "soundsEnabled")]
    pub sounds_enabled: bool,
    pub events: SettingsNotificationsEvents,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ConversationTitlesSettings {
    pub enabled: bool,
    pub model: ::std::option::Option<ModelSelection>,
}

/// When an agent that waits for background work is asked to check on it. The times are
/// minutes until the first check-in; each further one waits twice as long.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct CheckInSettings {
    pub enabled: bool,
    /// How long a background command runs.
    #[contract(int, range(min = 1, max = 1440))]
    #[serde(rename = "commandMinutes")]
    pub command_minutes: u64,
    /// How long a sub-agent goes without completing a step.
    #[contract(int, range(min = 1, max = 1440))]
    #[serde(rename = "subagentSilentMinutes")]
    pub subagent_silent_minutes: u64,
    /// How long a sub-agent runs in all.
    #[contract(int, range(min = 1, max = 1440))]
    #[serde(rename = "subagentRunMinutes")]
    pub subagent_run_minutes: u64,
}

string_enum!(TranscriptionModel {
    GptTranscribe = "gpt-transcribe",
    Gpt4oTranscribe = "gpt-4o-transcribe",
    Gpt4oMiniTranscribe = "gpt-4o-mini-transcribe",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[serde(tag = "provider")]
pub enum TranscriptionModelSelection {
    #[contract(strict)]
    #[serde(rename = "chatgpt")]
    Chatgpt { id: TranscriptionModel },
    #[contract(strict)]
    #[serde(rename = "local")]
    Local {
        #[contract(len(min = 1, max = 64), regex = "^[a-z0-9][a-z0-9.-]*$")]
        pack: ::std::string::String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct TranscriptionSettings {
    pub enabled: bool,
    pub model: ::std::option::Option<TranscriptionModelSelection>,
    #[contract(items(max = 10), each(trim, regex = "^[a-z]{2,3}(?:-[a-z]{2})?$"))]
    pub languages: ::std::vec::Vec<::std::string::String>,
    #[contract(
        items(max = 50),
        each(trim, regex = r#"^[^<>\r\n]+$"#, len(min = 1, max = 100))
    )]
    pub vocabulary: ::std::vec::Vec<::std::string::String>,
}

string_enum!(CompactionProfile {
    Aggressive = "aggressive",
    Balanced = "balanced",
    Conservative = "conservative",
    Custom = "custom",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct AutoCompactionSettings {
    pub auto: bool,
    pub profile: CompactionProfile,
    #[contract(int, range(min = 60, max = 90))]
    #[serde(rename = "customTriggerPercent")]
    pub custom_trigger_percent: u64,
    #[contract(int, range(min = 20000, max = 10000000))]
    #[serde(
        rename = "triggerTokenLimit",
        default,
        deserialize_with = "crate::presence",
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub trigger_token_limit: ::std::option::Option<::std::option::Option<u64>>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct SettingsLogging {
    pub level: ApplicationLogLevel,
    #[contract(int, range(gt = 0))]
    #[serde(rename = "retentionDays")]
    pub retention_days: u64,
    #[contract(int, range(gt = 0))]
    #[serde(rename = "maxBufferedLogs")]
    pub max_buffered_logs: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct SettingsRetry {
    pub enabled: bool,
    #[contract(int, range(min = 0))]
    #[serde(rename = "maxRetries")]
    pub max_retries: u64,
    #[contract(int, range(gt = 0))]
    #[serde(rename = "baseDelayMs")]
    pub base_delay_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract, Default)]
pub struct SettingsPermissions {
    #[contract(items(max = 256), check = "permissions::unique_exceptions")]
    pub exceptions: ::std::vec::Vec<PermissionException>,
}

string_enum!(SettingsToolsDisabledItem {
    PlanPresent = "plan_present",
    SubagentPrompt = "subagent_prompt",
    SubagentStatus = "subagent_status",
    SubagentStop = "subagent_stop",
    WebSearch = "web_search",
    WebFetch = "web_fetch",
    PythonExec = "python_exec",
    SubagentNew = "subagent_new",
    SubagentList = "subagent_list",
    Explore = "explore",
    ExplainImage = "explain_image",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct BashToolSettingsAutoPromotion {
    pub enabled: bool,
    #[contract(int, range(gt = 0, max = 86400000))]
    #[serde(rename = "afterMs")]
    pub after_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct BashToolSettings {
    #[contract(trim, len(min = 1))]
    #[serde(
        rename = "shellPath",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub shell_path: ::std::option::Option<::std::string::String>,
    #[serde(rename = "autoPromotion")]
    pub auto_promotion: BashToolSettingsAutoPromotion,
    #[contract(int, range(min = 1000, max = 3600000))]
    #[serde(rename = "maxTimeoutMs", default = "crate::defaults::d23")]
    pub max_timeout_ms: u64,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct PythonExecToolSettings {
    #[contract(trim, len(min = 1))]
    #[serde(
        rename = "interpreterPath",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub interpreter_path: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct PlanPresentToolSettings {
    #[contract(
        len(min = 1, max = 32),
        regex = "^[a-z0-9]+(-[a-z0-9]+)*$",
        message = "Name must use lowercase letters, numbers, and single hyphens"
    )]
    #[serde(rename = "approvalProfile")]
    pub approval_profile: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct SettingsTools {
    #[contract(check = "domains::disabled_tools")]
    pub disabled: ::std::vec::Vec<SettingsToolsDisabledItem>,
    pub bash: BashToolSettings,
    #[serde(rename = "pythonExec")]
    pub python_exec: PythonExecToolSettings,
    #[serde(rename = "planPresent")]
    pub plan_present: PlanPresentToolSettings,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
pub struct SettingsSkillsNerve {
    #[contract(each(len(min = 1)))]
    pub enabled: ::std::vec::Vec<::std::string::String>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
pub struct SettingsSkillsAgentBrowser {
    #[contract(each(len(min = 1)))]
    pub enabled: ::std::vec::Vec<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct SettingsSkills {
    #[contract(each(len(min = 1)))]
    pub disabled: ::std::vec::Vec<::std::string::String>,
    pub nerve: SettingsSkillsNerve,
    #[serde(rename = "agentBrowser")]
    pub agent_browser: SettingsSkillsAgentBrowser,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct Settings {
    #[contract(
        len(min = 1, max = 32),
        regex = "^[a-z0-9]+(-[a-z0-9]+)*$",
        message = "Name must use lowercase letters, numbers, and single hyphens"
    )]
    #[serde(
        rename = "defaultAgentProfile",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub default_agent_profile: ::std::option::Option<::std::string::String>,
    #[contract(
        trim,
        len(min = 1, max = 128),
        regex = "^[a-z0-9](?:[a-z0-9._-]*[a-z0-9])?$"
    )]
    #[serde(rename = "defaultPermissionRuleSetId")]
    pub default_permission_rule_set_id: ::std::string::String,
    #[serde(
        rename = "defaultModel",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub default_model: ::std::option::Option<ModelSelection>,
    #[serde(rename = "defaultThinkingLevel")]
    pub default_thinking_level: ThinkingLevel,
    pub application: ApplicationSettings,
    pub ui: SettingsUi,
    pub desktop: SettingsDesktop,
    pub notifications: SettingsNotifications,
    #[serde(rename = "conversationTitles", default = "crate::defaults::d20")]
    pub conversation_titles: ConversationTitlesSettings,
    #[serde(
        rename = "checkIns",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub check_ins: ::std::option::Option<CheckInSettings>,
    pub transcription: TranscriptionSettings,
    #[serde(default = "crate::defaults::d22")]
    pub speech: SpeechSettings,
    pub compaction: AutoCompactionSettings,
    pub logging: SettingsLogging,
    pub retry: SettingsRetry,
    pub permissions: SettingsPermissions,
    pub tools: SettingsTools,
    pub skills: SettingsSkills,
    #[serde(rename = "scopedModels")]
    pub scoped_models: ::std::vec::Vec<ModelSelection>,
}

string_enum!(SettingsDocumentId {
    Daemon = "daemon",
    Ui = "ui",
    Permissions = "permissions",
    Providers = "providers",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct SettingsHealthInvalidItem {
    pub id: SettingsDocumentId,
    pub path: ::std::string::String,
    pub reason: ::std::string::String,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
pub struct SettingsHealth {
    pub invalid: ::std::vec::Vec<SettingsHealthInvalidItem>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract, Default)]
#[serde(transparent)]
#[contract(object)]
pub struct SettingsGetParams(pub ::serde_json::Map<::std::string::String, ::serde_json::Value>);
newtype!(SettingsGetParams, ::serde_json::Map<::std::string::String, ::serde_json::Value>);

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
pub struct ApplicationSettingsPatchNetworkTunnel {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub enabled: ::std::option::Option<bool>,
    #[serde(
        rename = "httpsPort",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub https_port: ::std::option::Option<TunnelHttpsPort>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
pub struct ApplicationSettingsPatchNetwork {
    #[contract(trim, len(min = 1))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub host: ::std::option::Option<::std::string::String>,
    #[contract(int, range(min = 1, max = 65535))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub port: ::std::option::Option<u64>,
    #[serde(
        rename = "allowRemote",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub allow_remote: ::std::option::Option<bool>,
    #[serde(
        rename = "mobileHttps",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub mobile_https: ::std::option::Option<bool>,
    #[contract(int, range(min = 1, max = 65535))]
    #[serde(
        rename = "httpsPort",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub https_port: ::std::option::Option<u64>,
    #[contract(url_or_empty)]
    #[serde(
        rename = "publicUrl",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub public_url: ::std::option::Option<::std::string::String>,
    #[serde(
        rename = "trustProxy",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub trust_proxy: ::std::option::Option<TrustProxy>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub tunnel: ::std::option::Option<ApplicationSettingsPatchNetworkTunnel>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
pub struct ApplicationSettingsPatchDiagnostics {
    #[serde(
        rename = "loggingEnabled",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub logging_enabled: ::std::option::Option<bool>,
    #[serde(
        rename = "performanceEnabled",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub performance_enabled: ::std::option::Option<bool>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
pub struct ApplicationSettingsPatchDaemon {
    #[contract(int, range(gt = 0))]
    #[serde(
        rename = "startupTimeoutMs",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub startup_timeout_ms: ::std::option::Option<u64>,
    #[contract(int, range(min = 512))]
    #[serde(
        rename = "maxOldSpaceMb",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub max_old_space_mb: ::std::option::Option<u64>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
pub struct ApplicationSettingsPatchResources {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub mode: ::std::option::Option<ResourcePolicyMode>,
    #[contract(int, range(min = 1, max = 32))]
    #[serde(
        rename = "maxConcurrentModelRuns",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub max_concurrent_model_runs: ::std::option::Option<u64>,
    #[contract(int, range(min = 1, max = 16))]
    #[serde(
        rename = "maxParallelToolsPerRun",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub max_parallel_tools_per_run: ::std::option::Option<u64>,
    #[contract(int, range(min = 1, max = 256))]
    #[serde(
        rename = "maxActiveProcesses",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub max_active_processes: ::std::option::Option<u64>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
pub struct ApplicationSettingsPatchElectron {
    #[serde(
        rename = "ozonePlatform",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub ozone_platform: ::std::option::Option<ElectronOzonePlatform>,
    #[serde(
        rename = "fontRenderHinting",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub font_render_hinting: ::std::option::Option<ElectronFontRenderHinting>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
pub struct ApplicationSettingsPatch {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub network: ::std::option::Option<ApplicationSettingsPatchNetwork>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub diagnostics: ::std::option::Option<ApplicationSettingsPatchDiagnostics>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub daemon: ::std::option::Option<ApplicationSettingsPatchDaemon>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub resources: ::std::option::Option<ApplicationSettingsPatchResources>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub electron: ::std::option::Option<ApplicationSettingsPatchElectron>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
pub struct SettingsUpdateParamsUi {
    #[contract(int, range(min = -8, max = 8))]
    #[serde(
        rename = "zoomLevel",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub zoom_level: ::std::option::Option<i64>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
pub struct SettingsUpdateParamsDesktop {
    #[serde(
        rename = "closeToTray",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub close_to_tray: ::std::option::Option<bool>,
    #[serde(
        rename = "headerType",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub header_type: ::std::option::Option<HeaderType>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
pub struct SettingsUpdateParamsNotificationsEvents {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub question: ::std::option::Option<NotificationTone>,
    #[serde(
        rename = "planReview",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub plan_review: ::std::option::Option<NotificationTone>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub approval: ::std::option::Option<NotificationTone>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub completed: ::std::option::Option<NotificationTone>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub failed: ::std::option::Option<NotificationTone>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
pub struct SettingsUpdateParamsNotifications {
    #[serde(
        rename = "systemEnabled",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub system_enabled: ::std::option::Option<bool>,
    #[serde(
        rename = "soundsEnabled",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub sounds_enabled: ::std::option::Option<bool>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub events: ::std::option::Option<SettingsUpdateParamsNotificationsEvents>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
pub struct SettingsUpdateParamsTranscription {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub enabled: ::std::option::Option<bool>,
    #[serde(
        default,
        deserialize_with = "crate::presence",
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub model: ::std::option::Option<::std::option::Option<TranscriptionModelSelection>>,
    #[contract(items(max = 10), each(trim, regex = "^[a-z]{2,3}(?:-[a-z]{2})?$"))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub languages: ::std::option::Option<::std::vec::Vec<::std::string::String>>,
    #[contract(
        items(max = 50),
        each(trim, regex = r#"^[^<>\r\n]+$"#, len(min = 1, max = 100))
    )]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub vocabulary: ::std::option::Option<::std::vec::Vec<::std::string::String>>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
pub struct SettingsUpdateParamsLogging {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub level: ::std::option::Option<ApplicationLogLevel>,
    #[contract(int, range(gt = 0))]
    #[serde(
        rename = "retentionDays",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub retention_days: ::std::option::Option<u64>,
    #[contract(int, range(gt = 0))]
    #[serde(
        rename = "maxBufferedLogs",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub max_buffered_logs: ::std::option::Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract, Default)]
pub struct SettingsUpdateParamsPermissions {
    #[contract(items(max = 256), check = "permissions::unique_exceptions")]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub exceptions: ::std::option::Option<::std::vec::Vec<PermissionException>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract, Default)]
#[contract(strict)]
pub struct SettingsUpdateParams {
    #[serde(
        rename = "conversationTitles",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub conversation_titles: ::std::option::Option<ConversationTitlesSettings>,
    #[serde(
        rename = "checkIns",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub check_ins: ::std::option::Option<CheckInSettings>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub application: ::std::option::Option<ApplicationSettingsPatch>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub ui: ::std::option::Option<SettingsUpdateParamsUi>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub desktop: ::std::option::Option<SettingsUpdateParamsDesktop>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub notifications: ::std::option::Option<SettingsUpdateParamsNotifications>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub transcription: ::std::option::Option<SettingsUpdateParamsTranscription>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub speech: ::std::option::Option<SpeechSettingsPatch>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub logging: ::std::option::Option<SettingsUpdateParamsLogging>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub permissions: ::std::option::Option<SettingsUpdateParamsPermissions>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct SettingsUpdateResult {
    pub settings: Settings,
}

string_enum!(AccountState {
    Ready = "ready",
    NeedsSignIn = "needs_sign_in",
    Failed = "failed",
    Unavailable = "unavailable",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct AccountView {
    #[contract(len(min = 1))]
    pub kind: ::std::string::String,
    #[contract(len(min = 1))]
    pub id: ::std::string::String,
    #[contract(len(min = 1))]
    pub name: ::std::string::String,
    #[serde(serialize_with = "crate::num::js")]
    pub fields: ::serde_json::Map<::std::string::String, ::serde_json::Value>,
    pub level: Layer,
    #[contract(len(min = 1))]
    #[serde(
        rename = "projectId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub project_id: ::std::option::Option<::std::string::String>,
    pub state: AccountState,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub error: ::std::option::Option<::std::string::String>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
pub struct ApplicationConfigurationUpdateParamsLogging {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub level: ::std::option::Option<ApplicationLogLevel>,
    #[contract(int, range(gt = 0))]
    #[serde(
        rename = "retentionDays",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub retention_days: ::std::option::Option<u64>,
    #[contract(int, range(gt = 0))]
    #[serde(
        rename = "maxBufferedLogs",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub max_buffered_logs: ::std::option::Option<u64>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
pub struct ApplicationConfigurationUpdateParams {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub application: ::std::option::Option<ApplicationSettingsPatch>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub logging: ::std::option::Option<ApplicationConfigurationUpdateParamsLogging>,
}

string_enum!(ConversationTitlesTestResultVariant0Category {
    Success = "success",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct ConversationTitlesTestResultVariant0 {
    pub category: ConversationTitlesTestResultVariant0Category,
    pub title: ::std::string::String,
    #[serde(rename = "latencyMs", serialize_with = "crate::num::f64")]
    pub latency_ms: f64,
}

string_enum!(ConversationTitlesTestResultVariant1Category {
    Timeout = "timeout",
    Auth = "auth",
    RateLimit = "rate limit",
    InvalidOutput = "invalid output",
    Unavailable = "unavailable",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ConversationTitlesTestResultVariant1 {
    pub category: ConversationTitlesTestResultVariant1Category,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[serde(untagged)]
#[contract(tagged = "category")]
pub enum ConversationTitlesTestResult {
    Variant0(ConversationTitlesTestResultVariant0),
    Variant1(ConversationTitlesTestResultVariant1),
}
impl ::std::convert::From<ConversationTitlesTestResultVariant0> for ConversationTitlesTestResult {
    fn from(value: ConversationTitlesTestResultVariant0) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<ConversationTitlesTestResultVariant1> for ConversationTitlesTestResult {
    fn from(value: ConversationTitlesTestResultVariant1) -> Self {
        Self::Variant1(value)
    }
}

string_enum!(HomeAdmissionFailureKind {
    TooOld = "too_old",
    ManifestInvalid = "manifest_invalid",
    LedgerUnexpected = "ledger_unexpected",
    LayoutUnrecognized = "layout_unrecognized",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct HeaderConfigVariant0 {
    pub value: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct HeaderConfigVariant1 {
    #[contract(trim, len(min = 1))]
    pub credential: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[serde(untagged)]
pub enum HeaderConfig {
    Variant0(HeaderConfigVariant0),
    Variant1(HeaderConfigVariant1),
}
impl ::std::convert::From<HeaderConfigVariant0> for HeaderConfig {
    fn from(value: HeaderConfigVariant0) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<HeaderConfigVariant1> for HeaderConfig {
    fn from(value: HeaderConfigVariant1) -> Self {
        Self::Variant1(value)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct CustomProviderConfig {
    #[contract(
        len(min = 1, max = 64),
        regex = "^[a-z0-9][a-z0-9-]*$",
        message = "Use lowercase letters, numbers, and dashes (must start with a letter or number)."
    )]
    pub id: ::std::string::String,
    #[contract(trim, len(min = 1))]
    #[serde(rename = "displayName")]
    pub display_name: ::std::string::String,
    pub api: PiApi,
    #[contract(url)]
    #[serde(rename = "baseUrl")]
    pub base_url: ::std::string::String,
    pub headers: crate::Record<HeaderConfig>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    #[serde(serialize_with = "crate::num::js")]
    pub compat:
        ::std::option::Option<::serde_json::Map<::std::string::String, ::serde_json::Value>>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct DaemonConfigNetworkTunnel {
    pub enabled: bool,
    #[serde(rename = "httpsPort")]
    pub https_port: TunnelHttpsPort,
    #[contract(int, range(min = 1, max = 65535))]
    #[serde(
        rename = "listenerPort",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub listener_port: ::std::option::Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct DaemonConfigNetwork {
    #[contract(trim, len(min = 1))]
    pub host: ::std::string::String,
    #[contract(int, range(min = 1, max = 65535))]
    pub port: u64,
    #[serde(rename = "allowRemote")]
    pub allow_remote: bool,
    #[serde(rename = "mobileHttps")]
    pub mobile_https: bool,
    #[contract(int, range(min = 1, max = 65535))]
    #[serde(rename = "httpsPort")]
    pub https_port: u64,
    #[contract(trim, url)]
    #[serde(
        rename = "publicUrl",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub public_url: ::std::option::Option<::std::string::String>,
    #[serde(
        rename = "trustProxy",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub trust_proxy: ::std::option::Option<TrustProxy>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub tunnel: ::std::option::Option<DaemonConfigNetworkTunnel>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct DaemonConfigDiagnostics {
    #[serde(rename = "loggingEnabled")]
    pub logging_enabled: bool,
    #[serde(rename = "performanceEnabled")]
    pub performance_enabled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct DaemonConfigProcess {
    #[contract(int, range(gt = 0))]
    #[serde(rename = "startupTimeoutMs")]
    pub startup_timeout_ms: u64,
    #[contract(int, range(gt = 0))]
    #[serde(rename = "maxOldSpaceMb")]
    pub max_old_space_mb: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct DaemonConfigLogging {
    pub level: ApplicationLogLevel,
    #[contract(int, range(gt = 0))]
    #[serde(rename = "retentionDays")]
    pub retention_days: u64,
    #[contract(int, range(gt = 0))]
    #[serde(rename = "maxBufferedLogs")]
    pub max_buffered_logs: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct DaemonConfigElectron {
    #[serde(rename = "ozonePlatform")]
    pub ozone_platform: ElectronOzonePlatform,
    #[serde(rename = "fontRenderHinting")]
    pub font_render_hinting: ElectronFontRenderHinting,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct DaemonConfig {
    pub version: crate::lit::Int<1>,
    pub network: DaemonConfigNetwork,
    pub diagnostics: DaemonConfigDiagnostics,
    pub process: DaemonConfigProcess,
    pub logging: DaemonConfigLogging,
    pub electron: DaemonConfigElectron,
}

string_enum!(PermissionRuleConfigEffect {
    Allow = "allow",
    Deny = "deny",
});

string_enum!(PermissionRuleConfigMatcherKind {
    WholeTool = "whole_tool",
    PathGlob = "path_glob",
    CommandGlob = "command_glob",
    UrlGlob = "url_glob",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct PermissionRuleConfigMatcher {
    pub kind: PermissionRuleConfigMatcherKind,
    #[contract(trim, len(min = 1, max = 1024))]
    pub pattern: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct PermissionRuleConfig {
    #[contract(trim, len(min = 1, max = 128))]
    pub id: ::std::string::String,
    pub effect: PermissionRuleConfigEffect,
    #[contract(trim, len(min = 1, max = 128))]
    pub tool: ::std::string::String,
    pub matcher: PermissionRuleConfigMatcher,
    pub enabled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct LegacyPermissionsConfig {
    pub version: crate::lit::Int<1>,
    #[contract(items(max = 256))]
    pub rules: ::std::vec::Vec<PermissionRuleConfig>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ModelDefinitionConfig {
    #[contract(trim, len(min = 1))]
    pub provider: ::std::string::String,
    #[contract(trim, len(min = 1))]
    #[serde(rename = "modelId")]
    pub model_id: ::std::string::String,
    #[contract(trim, len(min = 1))]
    pub name: ::std::string::String,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub api: ::std::option::Option<PiApi>,
    #[contract(url)]
    #[serde(
        rename = "baseUrl",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub base_url: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub headers: ::std::option::Option<crate::Record<HeaderConfig>>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    #[serde(serialize_with = "crate::num::js")]
    pub compat:
        ::std::option::Option<::serde_json::Map<::std::string::String, ::serde_json::Value>>,
    pub reasoning: bool,
    #[serde(rename = "supportedThinkingLevels")]
    pub supported_thinking_levels: ::std::vec::Vec<ThinkingLevel>,
    #[serde(
        rename = "thinkingLevelMap",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub thinking_level_map:
        ::std::option::Option<crate::Record<::std::option::Option<::std::string::String>>>,
    pub input: ::std::vec::Vec<ModelInput>,
    pub cost: ModelCost,
    #[contract(int, range(min = 0))]
    #[serde(rename = "contextWindow")]
    pub context_window: u64,
    #[contract(int, range(min = 0))]
    #[serde(rename = "maxTokens")]
    pub max_tokens: u64,
    #[serde(
        rename = "samplingParams",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    #[serde(serialize_with = "crate::num::js")]
    pub sampling_params:
        ::std::option::Option<::serde_json::Map<::std::string::String, ::serde_json::Value>>,
}

string_enum!(NerveHomeClass {
    Standard = "standard",
    Disposable = "disposable",
});

string_enum!(NerveHomeManifestV1Format {
    NerveHome = "nerve-home",
});

string_enum!(NerveHomeManifestV1HomeClass {
    Standard = "standard",
    Disposable = "disposable",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct NerveHomeManifestV1MigrationsItem {
    pub id: ::std::string::String,
    #[contract(regex = "^[a-f0-9]{64}$")]
    pub checksum: ::std::string::String,
    #[contract(datetime)]
    #[serde(rename = "appliedAt")]
    pub applied_at: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct NerveHomeManifestV1 {
    pub format: NerveHomeManifestV1Format,
    pub version: crate::lit::Int<1>,
    #[serde(
        rename = "homeClass",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub home_class: ::std::option::Option<NerveHomeManifestV1HomeClass>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub migrations: ::std::option::Option<::std::vec::Vec<NerveHomeManifestV1MigrationsItem>>,
}

string_enum!(NerveHomeManifestV2Format {
    NerveHome = "nerve-home",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct NerveHomeManifestV2MigrationsItem {
    pub id: ::std::string::String,
    #[contract(regex = "^[a-f0-9]{64}$")]
    pub checksum: ::std::string::String,
    #[contract(datetime)]
    #[serde(rename = "appliedAt")]
    pub applied_at: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct NerveHomeManifestV2 {
    pub format: NerveHomeManifestV2Format,
    pub version: crate::lit::Int<2>,
    #[serde(rename = "homeClass")]
    pub home_class: NerveHomeClass,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub migrations: ::std::option::Option<::std::vec::Vec<NerveHomeManifestV2MigrationsItem>>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[serde(untagged)]
#[contract(tagged = "version")]
pub enum NerveHomeManifest {
    Variant0(NerveHomeManifestV1),
    Variant1(NerveHomeManifestV2),
}
impl ::std::convert::From<NerveHomeManifestV1> for NerveHomeManifest {
    fn from(value: NerveHomeManifestV1) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<NerveHomeManifestV2> for NerveHomeManifest {
    fn from(value: NerveHomeManifestV2) -> Self {
        Self::Variant1(value)
    }
}

string_enum!(ProviderAuthenticationConfigMethod {
    ApiKey = "api_key",
    Oauth = "oauth",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ProviderAuthenticationConfig {
    #[contract(trim, len(min = 1))]
    pub provider: ::std::string::String,
    pub method: ProviderAuthenticationConfigMethod,
    #[contract(trim, len(min = 1))]
    pub credential: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ProvidersConfig {
    pub version: crate::lit::Int<1>,
    pub providers: ::std::vec::Vec<CustomProviderConfig>,
    pub models: ::std::vec::Vec<ModelDefinitionConfig>,
    pub authentication: ::std::vec::Vec<ProviderAuthenticationConfig>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct UiConfigAppearance {
    #[contract(int, range(min = -8, max = 8))]
    #[serde(rename = "zoomLevel")]
    pub zoom_level: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct UiConfigDesktop {
    #[serde(rename = "closeToTray")]
    pub close_to_tray: bool,
    #[serde(rename = "headerType")]
    pub header_type: HeaderType,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct UiConfigNotificationsEvents {
    pub question: NotificationTone,
    #[serde(rename = "planReview")]
    pub plan_review: NotificationTone,
    pub approval: NotificationTone,
    pub completed: NotificationTone,
    pub failed: NotificationTone,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct UiConfigNotifications {
    #[serde(rename = "systemEnabled")]
    pub system_enabled: bool,
    #[serde(rename = "soundsEnabled")]
    pub sounds_enabled: bool,
    pub events: UiConfigNotificationsEvents,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct UiConfigTranscription {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub model: ::std::option::Option<TranscriptionModelSelection>,
    #[contract(items(max = 10), each(trim, len(min = 1)))]
    pub languages: ::std::vec::Vec<::std::string::String>,
    #[contract(items(max = 50), each(trim, len(min = 1, max = 100)))]
    pub vocabulary: ::std::vec::Vec<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct UiConfig {
    pub version: crate::lit::Int<1>,
    pub appearance: UiConfigAppearance,
    pub desktop: UiConfigDesktop,
    pub notifications: UiConfigNotifications,
    #[serde(rename = "conversationTitles", default = "crate::defaults::d94")]
    pub conversation_titles: ConversationTitlesSettings,
    /// An older home does not have it and uses the defaults.
    #[serde(
        rename = "checkIns",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub check_ins: ::std::option::Option<CheckInSettings>,
    pub transcription: UiConfigTranscription,
    #[serde(default = "crate::defaults::d95")]
    pub speech: SpeechSettings,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct UserConfiguration {
    pub daemon: DaemonConfig,
    pub ui: UiConfig,
    pub permissions: PermissionOverlayDocument,
    pub providers: ProvidersConfig,
}

string_enum!(SettingsResolutionRequestAction {
    Reset = "reset",
    Reload = "reload",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct SettingsResolutionRequest {
    pub id: SettingsDocumentId,
    pub action: SettingsResolutionRequestAction,
}

string_enum!(BuiltInColorTheme {
    NerveLight = "nerve-light",
    NerveDark = "nerve-dark",
    MelangeLight = "melange-light",
    MelangeDark = "melange-dark",
    Graphite = "graphite",
    Indigo = "indigo",
});

string_enum!(CacheWarmingMode {
    Off = "off",
    Streaming = "streaming",
    Idle = "idle",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[serde(untagged)]
pub enum ColorTheme {
    Variant0(BuiltInColorTheme),
    Variant1(
        #[contract(
            len(max = 140),
            regex = r#"^ext:[a-z][a-z0-9]*(?:-[a-z0-9]+)*\/[a-z][a-z0-9]*(?:-[a-z0-9]+)*$"#,
            message = "must look like ext:<extension-id>/<theme-id>"
        )]
        ::std::string::String,
    ),
}
impl ::std::convert::From<BuiltInColorTheme> for ColorTheme {
    fn from(value: BuiltInColorTheme) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<::std::string::String> for ColorTheme {
    fn from(value: ::std::string::String) -> Self {
        Self::Variant1(value)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ImageExplanationToolSettings {
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub model: ::std::option::Option<ModelSelection>,
    #[serde(rename = "thinkingLevel")]
    pub thinking_level: ThinkingLevel,
}

string_enum!(ToolOutputClearingMode {
    Off = "off",
    Conservative = "conservative",
    Balanced = "balanced",
    Aggressive = "aggressive",
});

pub type SettingsGetResult = Settings;

pub type ApplicationConfigurationGetResult = ApplicationConfigurationSnapshot;

pub type ApplicationConfigurationUpdateResult = ApplicationConfigurationSnapshot;
