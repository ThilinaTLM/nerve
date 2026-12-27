#[allow(unused_imports)]
use crate::*;
use nerve_contracts_derive::Contract;
use serde::{Deserialize, Serialize};

string_enum!(CredentialKeyAlgorithm {
    RsaOaep256A256Gcm = "RSA-OAEP-256+A256GCM",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct CredentialKey {
    #[contract(len(min = 1))]
    #[serde(rename = "keyId")]
    pub key_id: ::std::string::String,
    pub algorithm: CredentialKeyAlgorithm,
    #[contract(len(min = 1))]
    #[serde(rename = "publicKey")]
    pub public_key: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct EncryptedSecretEnvelope {
    #[contract(len(min = 1))]
    #[serde(rename = "keyId")]
    pub key_id: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(rename = "encryptedKey")]
    pub encrypted_key: ::std::string::String,
    #[contract(len(min = 1))]
    pub iv: ::std::string::String,
    #[contract(len(min = 1))]
    pub ciphertext: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct OAuthFlowInfoActiveAccount {
    #[contract(len(min = 1))]
    pub kind: ::std::string::String,
    #[contract(len(min = 1))]
    pub id: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct OauthChoiceOption {
    #[contract(len(min = 1))]
    pub id: ::std::string::String,
    #[contract(len(min = 1))]
    pub label: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub description: ::std::option::Option<::std::string::String>,
}

string_enum!(OauthBrowserManualEntryAcceptedInput {
    RedirectUrl = "redirect_url",
    AuthorizationInput = "authorization_input",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct OauthBrowserManualEntry {
    #[contract(len(min = 1))]
    #[serde(rename = "interactionId")]
    pub interaction_id: ::std::string::String,
    #[contract(len(min = 1))]
    pub label: ::std::string::String,
    #[contract(len(min = 1))]
    pub placeholder: ::std::string::String,
    #[serde(rename = "acceptedInput")]
    pub accepted_input: OauthBrowserManualEntryAcceptedInput,
}

string_enum!(OauthInteractionTextInputInputKind {
    Text = "text",
    Secret = "secret",
    Authorization = "authorization",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct OauthInteractionLink {
    #[contract(url)]
    pub url: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub label: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[serde(tag = "type")]
pub enum OauthInteraction {
    #[contract(strict)]
    #[serde(rename = "starting")]
    Starting,
    #[contract(strict)]
    #[serde(rename = "choice")]
    Choice {
        #[contract(len(min = 1))]
        #[serde(rename = "interactionId")]
        interaction_id: ::std::string::String,
        #[contract(len(min = 1))]
        message: ::std::string::String,
        #[contract(items(min = 1))]
        options: ::std::vec::Vec<OauthChoiceOption>,
    },
    #[contract(strict)]
    #[serde(rename = "browser")]
    Browser {
        #[contract(url)]
        #[serde(rename = "authorizationUrl")]
        authorization_url: ::std::string::String,
        #[contract(len(min = 1))]
        instructions: ::std::string::String,
        #[serde(
            rename = "manualEntry",
            default,
            skip_serializing_if = "::std::option::Option::is_none"
        )]
        manual_entry: ::std::option::Option<OauthBrowserManualEntry>,
    },
    #[contract(strict)]
    #[serde(rename = "device_code")]
    DeviceCode {
        #[contract(url)]
        #[serde(rename = "verificationUrl")]
        verification_url: ::std::string::String,
        #[contract(len(min = 1))]
        #[serde(rename = "userCode")]
        user_code: ::std::string::String,
        #[contract(datetime)]
        #[serde(
            rename = "expiresAt",
            default,
            skip_serializing_if = "::std::option::Option::is_none"
        )]
        expires_at: ::std::option::Option<::std::string::String>,
        #[contract(range(gt = 0))]
        #[serde(
            rename = "intervalSeconds",
            default,
            skip_serializing_if = "::std::option::Option::is_none",
            serialize_with = "crate::num::opt"
        )]
        interval_seconds: ::std::option::Option<f64>,
    },
    #[contract(strict)]
    #[serde(rename = "text_input")]
    TextInput {
        #[contract(len(min = 1))]
        #[serde(rename = "interactionId")]
        interaction_id: ::std::string::String,
        #[contract(len(min = 1))]
        message: ::std::string::String,
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        placeholder: ::std::option::Option<::std::string::String>,
        #[serde(rename = "inputKind")]
        input_kind: OauthInteractionTextInputInputKind,
        #[serde(rename = "allowEmpty")]
        allow_empty: bool,
    },
    #[contract(strict)]
    #[serde(rename = "progress")]
    Progress {
        #[contract(len(min = 1))]
        message: ::std::string::String,
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        links: ::std::option::Option<::std::vec::Vec<OauthInteractionLink>>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct OAuthFlowInfoSucceededAccount {
    #[contract(len(min = 1))]
    pub kind: ::std::string::String,
    #[contract(len(min = 1))]
    pub id: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct OAuthFlowInfoFailedAccount {
    #[contract(len(min = 1))]
    pub kind: ::std::string::String,
    #[contract(len(min = 1))]
    pub id: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct OauthFailure {
    #[contract(len(min = 1))]
    pub message: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub detail: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct OAuthFlowInfoCancelledAccount {
    #[contract(len(min = 1))]
    pub kind: ::std::string::String,
    #[contract(len(min = 1))]
    pub id: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
#[serde(tag = "state")]
pub enum OAuthFlowInfo {
    #[contract(strict)]
    #[contract(tag_at = 6)]
    #[serde(rename = "active")]
    Active {
        #[contract(starts_with = "authflow_")]
        #[serde(rename = "flowId")]
        flow_id: ::std::string::String,
        #[contract(len(min = 1))]
        provider: ::std::string::String,
        #[contract(len(min = 1))]
        #[serde(rename = "providerName")]
        provider_name: ::std::string::String,
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        account: ::std::option::Option<OAuthFlowInfoActiveAccount>,
        #[contract(datetime)]
        #[serde(rename = "createdAt")]
        created_at: ::std::string::String,
        #[contract(datetime)]
        #[serde(rename = "updatedAt")]
        updated_at: ::std::string::String,
        interaction: OauthInteraction,
    },
    #[contract(strict)]
    #[contract(tag_at = 6)]
    #[serde(rename = "succeeded")]
    Succeeded {
        #[contract(starts_with = "authflow_")]
        #[serde(rename = "flowId")]
        flow_id: ::std::string::String,
        #[contract(len(min = 1))]
        provider: ::std::string::String,
        #[contract(len(min = 1))]
        #[serde(rename = "providerName")]
        provider_name: ::std::string::String,
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        account: ::std::option::Option<OAuthFlowInfoSucceededAccount>,
        #[contract(datetime)]
        #[serde(rename = "createdAt")]
        created_at: ::std::string::String,
        #[contract(datetime)]
        #[serde(rename = "updatedAt")]
        updated_at: ::std::string::String,
        #[contract(len(min = 1))]
        #[serde(rename = "successMessage")]
        success_message: ::std::string::String,
    },
    #[contract(strict)]
    #[contract(tag_at = 6)]
    #[serde(rename = "failed")]
    Failed {
        #[contract(starts_with = "authflow_")]
        #[serde(rename = "flowId")]
        flow_id: ::std::string::String,
        #[contract(len(min = 1))]
        provider: ::std::string::String,
        #[contract(len(min = 1))]
        #[serde(rename = "providerName")]
        provider_name: ::std::string::String,
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        account: ::std::option::Option<OAuthFlowInfoFailedAccount>,
        #[contract(datetime)]
        #[serde(rename = "createdAt")]
        created_at: ::std::string::String,
        #[contract(datetime)]
        #[serde(rename = "updatedAt")]
        updated_at: ::std::string::String,
        failure: OauthFailure,
    },
    #[contract(strict)]
    #[contract(tag_at = 6)]
    #[serde(rename = "cancelled")]
    Cancelled {
        #[contract(starts_with = "authflow_")]
        #[serde(rename = "flowId")]
        flow_id: ::std::string::String,
        #[contract(len(min = 1))]
        provider: ::std::string::String,
        #[contract(len(min = 1))]
        #[serde(rename = "providerName")]
        provider_name: ::std::string::String,
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        account: ::std::option::Option<OAuthFlowInfoCancelledAccount>,
        #[contract(datetime)]
        #[serde(rename = "createdAt")]
        created_at: ::std::string::String,
        #[contract(datetime)]
        #[serde(rename = "updatedAt")]
        updated_at: ::std::string::String,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract, Default)]
#[serde(transparent)]
#[contract(object)]
pub struct AuthProvidersListParams(
    pub ::serde_json::Map<::std::string::String, ::serde_json::Value>,
);
newtype!(AuthProvidersListParams, ::serde_json::Map<::std::string::String, ::serde_json::Value>);

string_enum!(CredentialType {
    ApiKey = "api_key",
    Oauth = "oauth",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct AuthProviderMetadata {
    #[contract(len(min = 1))]
    pub provider: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(rename = "displayName")]
    pub display_name: ::std::string::String,
    #[serde(rename = "supportsApiKey")]
    pub supports_api_key: bool,
    #[serde(rename = "supportsOAuth")]
    pub supports_o_auth: bool,
    #[serde(
        rename = "oauthName",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub oauth_name: ::std::option::Option<::std::string::String>,
    pub configured: bool,
    #[serde(
        rename = "credentialType",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub credential_type: ::std::option::Option<CredentialType>,
    #[serde(
        rename = "envVar",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub env_var: ::std::option::Option<::std::string::String>,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub warning: ::std::option::Option<::std::string::String>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
pub struct AuthProvidersListResult {
    pub providers: ::std::vec::Vec<AuthProviderMetadata>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract)]
pub struct AccountsSaveParams {
    #[contract(len(min = 1, max = 64))]
    pub kind: ::std::string::String,
    #[contract(len(min = 1, max = 256))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub id: ::std::option::Option<::std::string::String>,
    #[contract(len(max = 256))]
    pub name: ::std::string::String,
    #[serde(serialize_with = "crate::num::js")]
    pub fields: ::serde_json::Map<::std::string::String, ::serde_json::Value>,
    #[contract(keys(len(min = 1, max = 64)))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub secrets: ::std::option::Option<crate::Record<EncryptedSecretEnvelope>>,
    #[contract(len(min = 1, max = 256))]
    #[serde(
        rename = "projectId",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub project_id: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct AccountsDeleteParams {
    #[contract(len(min = 1, max = 64))]
    pub kind: ::std::string::String,
    #[contract(len(min = 1, max = 256))]
    pub id: ::std::string::String,
}

string_enum!(IntegrationHealthStatus {
    Verified = "verified",
    Rejected = "rejected",
    Restricted = "restricted",
    Unavailable = "unavailable",
    Unreachable = "unreachable",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct AccountHealth {
    #[contract(len(min = 1))]
    pub kind: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(rename = "accountId")]
    pub account_id: ::std::string::String,
    pub status: IntegrationHealthStatus,
    #[contract(datetime)]
    #[serde(rename = "checkedAt")]
    pub checked_at: ::std::string::String,
    #[contract(len(max = 2000))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub message: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct AccountsMoveParams {
    #[contract(len(min = 1, max = 64))]
    pub kind: ::std::string::String,
    #[contract(len(min = 1, max = 256))]
    pub id: ::std::string::String,
    #[contract(len(min = 1, max = 256))]
    #[serde(rename = "projectId")]
    pub project_id: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct AccountsDuplicateParams {
    #[contract(len(min = 1, max = 64))]
    pub kind: ::std::string::String,
    #[contract(len(min = 1, max = 256))]
    pub id: ::std::string::String,
    #[contract(len(min = 1, max = 256))]
    #[serde(rename = "projectId")]
    pub project_id: ::std::option::Option<::std::string::String>,
    #[contract(len(min = 1, max = 256))]
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub name: ::std::option::Option<::std::string::String>,
}

string_enum!(OauthFlowState {
    Active = "active",
    Succeeded = "succeeded",
    Failed = "failed",
    Cancelled = "cancelled",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ProviderApiKey {
    #[contract(len(min = 1))]
    pub provider: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(rename = "envVar")]
    pub env_var: ::std::string::String,
    pub configured: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[serde(tag = "type")]
pub enum RespondOAuthFlowRequest {
    #[contract(strict)]
    #[serde(rename = "select")]
    Select {
        #[contract(len(min = 1))]
        #[serde(rename = "interactionId")]
        interaction_id: ::std::string::String,
        #[contract(len(min = 1))]
        #[serde(rename = "selectedId")]
        selected_id: ::std::string::String,
    },
    #[contract(strict)]
    #[serde(rename = "text")]
    Text {
        #[contract(len(min = 1))]
        #[serde(rename = "interactionId")]
        interaction_id: ::std::string::String,
        value: ::std::string::String,
    },
    #[contract(strict)]
    #[serde(rename = "manual_redirect")]
    ManualRedirect {
        #[contract(len(min = 1))]
        #[serde(rename = "interactionId")]
        interaction_id: ::std::string::String,
        #[contract(len(min = 1))]
        value: ::std::string::String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(check = "domains::provider_key")]
pub struct SetProviderApiKeyRequest {
    #[contract(len(min = 1))]
    pub provider: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(
        rename = "apiKey",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub api_key: ::std::option::Option<::std::string::String>,
    #[serde(
        rename = "encryptedApiKey",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub encrypted_api_key: ::std::option::Option<EncryptedSecretEnvelope>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct StartOAuthFlowRequest {
    #[contract(len(min = 1))]
    pub provider: ::std::string::String,
}

pub type AccountsSignInParams = AccountsDeleteParams;

pub type AccountsTestParams = AccountsDeleteParams;

pub type AccountsClearCredentialsParams = AccountsDeleteParams;
