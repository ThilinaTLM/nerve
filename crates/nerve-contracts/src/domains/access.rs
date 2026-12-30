#[allow(unused_imports)]
use crate::*;
use nerve_contracts_derive::Contract;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[serde(tag = "code")]
pub enum TunnelProblem {
    #[serde(rename = "not_installed")]
    NotInstalled,
    #[serde(rename = "not_running")]
    NotRunning,
    #[serde(rename = "no_magic_dns")]
    NoMagicDns,
    #[serde(rename = "serve_not_enabled")]
    ServeNotEnabled {
        #[contract(url)]
        #[serde(
            rename = "approvalUrl",
            default,
            skip_serializing_if = "::std::option::Option::is_none"
        )]
        approval_url: ::std::option::Option<::std::string::String>,
    },
    #[serde(rename = "permission_denied")]
    PermissionDenied,
    #[serde(rename = "port_in_use")]
    PortInUse {
        #[contract(int)]
        #[serde(rename = "httpsPort")]
        https_port: i64,
    },
    #[serde(rename = "funnel_enabled")]
    FunnelEnabled {
        #[contract(int)]
        #[serde(rename = "httpsPort")]
        https_port: i64,
    },
    #[serde(rename = "entry_changed")]
    EntryChanged,
    #[serde(rename = "command_failed")]
    CommandFailed { detail: ::std::string::String },
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[serde(tag = "state")]
pub enum TunnelStatus {
    #[serde(rename = "off")]
    Off,
    #[serde(rename = "starting")]
    Starting,
    #[serde(rename = "certificate")]
    Certificate {
        #[contract(url)]
        url: ::std::string::String,
    },
    #[serde(rename = "ready")]
    Ready {
        #[contract(url)]
        url: ::std::string::String,
    },
    #[serde(rename = "problem")]
    Problem { problem: TunnelProblem },
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[serde(tag = "state")]
pub enum IrohStatus {
    #[serde(rename = "off")]
    Off,
    #[serde(rename = "starting")]
    Starting,
    #[serde(rename = "ready")]
    Ready { address: ::std::string::String },
    #[serde(rename = "problem")]
    Problem { detail: ::std::string::String },
}

string_enum!(DeviceKind {
    Browser = "browser",
    Mobile = "mobile",
    Desktop = "desktop",
    Cli = "cli",
});

string_enum!(DeviceMethod {
    Pairing = "pairing",
    Passkey = "passkey",
    LegacyToken = "legacy-token",
});

string_enum!(DeviceViewStatus {
    Active = "active",
    Expired = "expired",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct DeviceView {
    pub id: ::std::string::String,
    #[contract(len(min = 1, max = 80))]
    pub name: ::std::string::String,
    pub kind: DeviceKind,
    #[serde(rename = "createdAt", serialize_with = "crate::num::f64")]
    pub created_at: f64,
    #[serde(rename = "lastSeenAt", serialize_with = "crate::num::f64")]
    pub last_seen_at: f64,
    #[serde(
        rename = "lastSeenIp",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub last_seen_ip: ::std::option::Option<::std::string::String>,
    #[contract(len(max = 200))]
    #[serde(
        rename = "userAgent",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub user_agent: ::std::option::Option<::std::string::String>,
    pub method: DeviceMethod,
    #[serde(rename = "expiresAt", serialize_with = "crate::num::f64")]
    pub expires_at: f64,
    pub status: DeviceViewStatus,
    #[serde(rename = "idleExpiresAt", serialize_with = "crate::num::f64")]
    pub idle_expires_at: f64,
    pub current: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract, Default)]
pub struct ListDevicesResponse {
    pub devices: ::std::vec::Vec<DeviceView>,
}

string_enum!(PairingPurpose {
    Mobile = "mobile",
    Browser = "browser",
    Desktop = "desktop",
});

string_enum!(PairingLinkKind {
    Public = "public",
    Tunnel = "tunnel",
    Lan = "lan",
    Tailscale = "tailscale",
    Vpn = "vpn",
    Iroh = "iroh",
    Other = "other",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct PairingLink {
    pub kind: PairingLinkKind,
    pub label: ::std::string::String,
    pub url: ::std::string::String,
    #[serde(
        rename = "setupUrl",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub setup_url: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct PairingCode {
    pub code: ::std::string::String,
    #[serde(rename = "expiresAt", serialize_with = "crate::num::f64")]
    pub expires_at: f64,
    pub purpose: PairingPurpose,
    pub links: ::std::vec::Vec<PairingLink>,
}

string_enum!(AccessPrincipalKind {
    Local = "local",
    Device = "device",
    None = "none",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct Device {
    pub id: ::std::string::String,
    #[contract(len(min = 1, max = 80))]
    pub name: ::std::string::String,
    pub kind: DeviceKind,
    #[serde(rename = "createdAt", serialize_with = "crate::num::f64")]
    pub created_at: f64,
    #[serde(rename = "lastSeenAt", serialize_with = "crate::num::f64")]
    pub last_seen_at: f64,
    #[serde(
        rename = "lastSeenIp",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub last_seen_ip: ::std::option::Option<::std::string::String>,
    #[contract(len(max = 200))]
    #[serde(
        rename = "userAgent",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub user_agent: ::std::option::Option<::std::string::String>,
    pub method: DeviceMethod,
    #[serde(rename = "expiresAt", serialize_with = "crate::num::f64")]
    pub expires_at: f64,
}

string_enum!(AccessSessionPairingBlockedReason {
    PlaintextTransport = "plaintext_transport",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct AccessSession {
    pub authenticated: bool,
    pub principal: AccessPrincipalKind,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub device: ::std::option::Option<Device>,
    #[serde(rename = "secureTransport")]
    pub secure_transport: bool,
    #[serde(rename = "pairingAvailable")]
    pub pairing_available: bool,
    #[serde(
        rename = "pairingBlockedReason",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub pairing_blocked_reason: ::std::option::Option<AccessSessionPairingBlockedReason>,
    #[serde(
        rename = "publicUrl",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub public_url: ::std::option::Option<::std::string::String>,
}

string_enum!(AccessAuditEventType {
    Pair = "pair",
    Failed = "failed",
    Revoked = "revoked",
    Rotated = "rotated",
    LocalTokenRotated = "local_token_rotated",
    Cleared = "cleared",
    LegacyBearer = "legacy_bearer",
    Login = "login",
    PasskeyRegistered = "passkey_registered",
    PasskeyRemoved = "passkey_removed",
    Reset = "reset",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct AccessAuditEvent {
    #[serde(serialize_with = "crate::num::f64")]
    pub at: f64,
    #[serde(rename = "type")]
    pub type_: AccessAuditEventType,
    #[serde(
        rename = "deviceId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub device_id: ::std::option::Option<::std::string::String>,
    #[serde(
        rename = "deviceName",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub device_name: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub ip: ::std::option::Option<::std::string::String>,
    #[serde(
        rename = "userAgent",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub user_agent: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub detail: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[serde(untagged)]
pub enum TunnelHttpsPort {
    Variant0(crate::lit::Int<443>),
    Variant1(crate::lit::Int<8443>),
    Variant2(crate::lit::Int<10000>),
}
impl ::std::convert::From<crate::lit::Int<443>> for TunnelHttpsPort {
    fn from(value: crate::lit::Int<443>) -> Self {
        Self::Variant0(value)
    }
}
impl ::std::convert::From<crate::lit::Int<8443>> for TunnelHttpsPort {
    fn from(value: crate::lit::Int<8443>) -> Self {
        Self::Variant1(value)
    }
}
impl ::std::convert::From<crate::lit::Int<10000>> for TunnelHttpsPort {
    fn from(value: crate::lit::Int<10000>) -> Self {
        Self::Variant2(value)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct AccessPresenceReportParams {
    pub active: bool,
    pub muted: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct AccessPresenceReportResult {
    pub ok: crate::lit::True,
}

string_enum!(AccessErrorCode {
    Unauthorized = "UNAUTHORIZED",
    Forbidden = "FORBIDDEN",
    MisdirectedRequest = "MISDIRECTED_REQUEST",
    TlsRequired = "TLS_REQUIRED",
    RateLimited = "RATE_LIMITED",
    PairingCodeInvalid = "PAIRING_CODE_INVALID",
    LocalOnly = "LOCAL_ONLY",
    DeviceNotFound = "DEVICE_NOT_FOUND",
});

string_enum!(CredentialDelivery {
    Cookie = "cookie",
    Bearer = "bearer",
});

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct DeviceGrant {
    pub device: Device,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub credential: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract, Default)]
pub struct ListAuditEventsResponse {
    pub events: ::std::vec::Vec<AccessAuditEvent>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct LogoutResponse {
    pub ok: crate::lit::True,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct PairRedeemRequest {
    #[contract(len(min = 1, max = 32))]
    pub code: ::std::string::String,
    #[contract(len(min = 1, max = 80))]
    #[serde(rename = "deviceName")]
    pub device_name: ::std::string::String,
    pub kind: DeviceKind,
    #[serde(default = "crate::defaults::d69")]
    pub delivery: CredentialDelivery,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct PairingCodeCreateRequest {
    pub purpose: PairingPurpose,
    #[contract(int, range(min = 30, max = 300))]
    #[serde(rename = "ttlSeconds", default = "crate::defaults::d70")]
    pub ttl_seconds: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct RenameDeviceRequest {
    #[contract(trim, len(min = 1, max = 80))]
    pub name: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct RevokeAllDevicesRequest {
    #[serde(rename = "keepCurrent", default = "crate::defaults::d71")]
    pub keep_current: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct RevokeAllDevicesResponse {
    #[contract(int)]
    pub revoked: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct RotateLocalTokenResponse {
    #[serde(rename = "rotatedAt", serialize_with = "crate::num::f64")]
    pub rotated_at: f64,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct SocketTicket {
    pub ticket: ::std::string::String,
}

string_enum!(PushPayloadAttentionReason {
    Input = "input",
    Finished = "finished",
    Failed = "failed",
    Interrupted = "interrupted",
});

string_enum!(PushPayloadAttentionInputKind {
    Approval = "approval",
    UserInput = "user_input",
    PlanReview = "plan_review",
    ConfigurationBlocked = "configuration_blocked",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[serde(tag = "type")]
pub enum PushPayload {
    #[serde(rename = "attention")]
    Attention {
        #[serde(rename = "conversationId")]
        conversation_id: ::std::string::String,
        #[serde(rename = "openConversationId")]
        open_conversation_id: ::std::string::String,
        reason: PushPayloadAttentionReason,
        #[serde(
            rename = "inputKind",
            default,
            skip_serializing_if = "::std::option::Option::is_none"
        )]
        input_kind: ::std::option::Option<PushPayloadAttentionInputKind>,
        #[serde(rename = "conversationTitle")]
        conversation_title: ::std::string::String,
        #[serde(
            rename = "projectName",
            default,
            skip_serializing_if = "::std::option::Option::is_none"
        )]
        project_name: ::std::option::Option<::std::string::String>,
        #[serde(
            rename = "subAgentTitle",
            default,
            skip_serializing_if = "::std::option::Option::is_none"
        )]
        sub_agent_title: ::std::option::Option<::std::string::String>,
    },
    #[serde(rename = "test")]
    Test,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct PushState {
    #[serde(rename = "publicKey")]
    pub public_key: ::std::string::String,
    pub subscribed: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct PushSubscriptionKeys {
    #[contract(len(min = 1))]
    pub p256dh: ::std::string::String,
    #[contract(len(min = 1))]
    pub auth: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct PushSubscription {
    #[contract(url, starts_with = "https://")]
    pub endpoint: ::std::string::String,
    pub keys: PushSubscriptionKeys,
}
