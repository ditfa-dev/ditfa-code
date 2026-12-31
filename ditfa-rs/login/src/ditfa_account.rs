//! Connecting the CLI to a Ditfa account.
//!
//! Two routes end in the same place, a `dt-` API key stored in `auth.json`:
//!
//! - **Sign in with Ditfa**: the device flow served by the Ditfa API under
//!   `/api/cli/device-auth`. The CLI shows a short code, the user approves it on
//!   chat.ditfa.com, and the server mints an API key tied to their subscription.
//! - **API key**: a key the user created at chat.ditfa.com/api-keys, checked
//!   against `/api/v1/models` before it is saved.

use std::time::Duration;
use std::time::Instant;

use ditfa_http_client::HttpClient;
use ditfa_model_provider_info::DITFA_API_BASE_URL;
use ditfa_model_provider_info::DITFA_API_ORIGIN;
use ditfa_model_provider_info::DITFA_CLIENT_HEADER;
use ditfa_model_provider_info::DITFA_WEB_URL;
use http::StatusCode;
use serde::Deserialize;
use serde::Serialize;
use serde_json::Value;

use crate::default_client::create_client_without_request_logging;

/// Prefix every Ditfa API key starts with.
pub const DITFA_API_KEY_PREFIX: &str = "dt-";

/// Environment variable that points the CLI at another Ditfa API origin
/// (for example a staging server).
pub const DITFA_API_ORIGIN_ENV_VAR: &str = "DITFA_API_ORIGIN";

const CLIENT_NAME: &str = "Ditfa Code CLI";
/// The server keeps a pending sign-in for five minutes.
const DEFAULT_EXPIRES_IN: u64 = 300;
const DEFAULT_INTERVAL: u64 = 5;

fn api_origin() -> String {
    std::env::var(DITFA_API_ORIGIN_ENV_VAR)
        .ok()
        .map(|value| value.trim().trim_end_matches('/').to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| DITFA_API_ORIGIN.to_string())
}

fn api_base_url() -> String {
    match std::env::var(DITFA_API_ORIGIN_ENV_VAR) {
        Ok(value) if !value.trim().is_empty() => format!("{}/api/v1", api_origin()),
        _ => DITFA_API_BASE_URL.to_string(),
    }
}

/// A pending "Sign in with Ditfa" request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DitfaDeviceCode {
    /// Short code the user confirms in the browser, formatted `ABCD-EFGH`.
    pub user_code: String,
    /// Page that approves this sign-in, with the code already filled in.
    pub verification_url: String,
    device_code: String,
    interval: Duration,
    expires_in: Duration,
}

/// The account a sign-in connected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DitfaAccount {
    pub api_key: String,
    pub email: Option<String>,
    pub plan: Option<String>,
}

/// Why a sign-in or key check did not succeed, phrased for the user.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DitfaAccountError {
    #[error("That doesn't look like a Ditfa API key. Keys start with `dt-`.")]
    MalformedKey,
    #[error("This API key is not valid or has been revoked.")]
    InvalidKey,
    #[error(
        "Ditfa Code CLI needs a Plus, Pro or Premium plan. Upgrade at {DITFA_WEB_URL}/pricing."
    )]
    PlanRequired,
    #[error("This Ditfa account is disabled.")]
    AccountDisabled,
    #[error("The sign-in code expired. Start again to get a new one.")]
    Expired,
    #[error("Too many attempts. Wait a minute, then try again.")]
    RateLimited,
    #[error("No model is available for your AI apps. Open {DITFA_WEB_URL}/integrations.")]
    NoModel,
    #[error("Couldn't reach Ditfa: {0}")]
    Network(String),
    #[error("Ditfa returned an unexpected response: {0}")]
    Unexpected(String),
}

impl DitfaAccountError {
    fn from_status(status: StatusCode, body: &str) -> Self {
        let code = serde_json::from_str::<Value>(body).ok().and_then(|json| {
            json.pointer("/error/code")
                .or_else(|| json.get("error"))
                .and_then(Value::as_str)
                .map(str::to_string)
        });
        match (status, code.as_deref()) {
            (_, Some("plan_required")) => Self::PlanRequired,
            (_, Some("account_disabled")) => Self::AccountDisabled,
            (_, Some("slow_down" | "rate_limit_exceeded")) => Self::RateLimited,
            (StatusCode::UNAUTHORIZED, _) => Self::InvalidKey,
            (StatusCode::FORBIDDEN, _) => Self::PlanRequired,
            (StatusCode::TOO_MANY_REQUESTS, _) => Self::RateLimited,
            _ => Self::Unexpected(format!("HTTP {status}")),
        }
    }
}

/// Requests carry API keys and one-time device codes, so they are not logged.
fn client() -> HttpClient {
    create_client_without_request_logging()
}

fn network(err: impl std::fmt::Display) -> DitfaAccountError {
    DitfaAccountError::Network(err.to_string())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DeviceAuthRequest<'a> {
    client_name: &'a str,
    client_os: &'a str,
    client_version: &'a str,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct DeviceAuthResponse {
    device_code: String,
    user_code: String,
    #[serde(default)]
    verification_url: Option<String>,
    #[serde(default)]
    expires_in: Option<u64>,
    #[serde(default)]
    interval: Option<u64>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PollRequest<'a> {
    device_code: &'a str,
}

#[derive(Deserialize)]
struct PollUser {
    #[serde(default)]
    email: Option<String>,
    #[serde(default)]
    plan: Option<String>,
}

#[derive(Deserialize)]
struct PollResponse {
    token: String,
    #[serde(default)]
    user: Option<PollUser>,
}

fn format_user_code(code: &str) -> String {
    if code.len() == 8 && code.is_ascii() {
        format!("{}-{}", &code[..4], &code[4..])
    } else {
        code.to_string()
    }
}

/// Approval page for a code. The server builds this URL from its own public
/// address, which may point at the marketing site; the page itself lives on
/// the chat app, so the CLI builds it from the chat app's address.
fn verification_url(user_code: &str, server_url: Option<&str>) -> String {
    match server_url {
        Some(url) if url.contains("/auth/device") && !url.starts_with("https://ditfa.com") => {
            url.to_string()
        }
        _ => format!("{DITFA_WEB_URL}/auth/device?code={user_code}"),
    }
}

/// Starts "Sign in with Ditfa" and returns the code to show the user.
pub async fn request_ditfa_device_code(
    client_version: &str,
) -> Result<DitfaDeviceCode, DitfaAccountError> {
    let response = client()
        .post(format!("{}/api/cli/device-auth", api_origin()))
        .header(http::header::CONTENT_TYPE, "application/json")
        .header(DITFA_CLIENT_HEADER, "cli")
        .json(&DeviceAuthRequest {
            client_name: CLIENT_NAME,
            client_os: std::env::consts::OS,
            client_version,
        })
        .send()
        .await
        .map_err(network)?;
    let status = response.status();
    let body = response.text().await.map_err(network)?;
    if !status.is_success() {
        return Err(DitfaAccountError::from_status(status, &body));
    }
    let parsed: DeviceAuthResponse = serde_json::from_str(&body)
        .map_err(|err| DitfaAccountError::Unexpected(err.to_string()))?;
    Ok(DitfaDeviceCode {
        verification_url: verification_url(&parsed.user_code, parsed.verification_url.as_deref()),
        user_code: format_user_code(&parsed.user_code),
        device_code: parsed.device_code,
        interval: Duration::from_secs(parsed.interval.unwrap_or(DEFAULT_INTERVAL).max(1)),
        expires_in: Duration::from_secs(parsed.expires_in.unwrap_or(DEFAULT_EXPIRES_IN)),
    })
}

/// Waits until the user approves the code in the browser, then returns the
/// API key the server minted for this CLI.
pub async fn complete_ditfa_device_login(
    code: &DitfaDeviceCode,
) -> Result<DitfaAccount, DitfaAccountError> {
    let client = client();
    let url = format!("{}/api/cli/device-auth/poll", api_origin());
    let deadline = Instant::now() + code.expires_in;
    let mut interval = code.interval;
    loop {
        tokio::time::sleep(interval).await;
        let response = client
            .post(&url)
            .header(http::header::CONTENT_TYPE, "application/json")
            .header(DITFA_CLIENT_HEADER, "cli")
            .json(&PollRequest {
                device_code: &code.device_code,
            })
            .send()
            .await
            .map_err(network)?;
        let status = response.status();
        let body = response.text().await.map_err(network)?;
        match status {
            StatusCode::OK => {
                let parsed: PollResponse = serde_json::from_str(&body)
                    .map_err(|err| DitfaAccountError::Unexpected(err.to_string()))?;
                let user = parsed.user.unwrap_or(PollUser {
                    email: None,
                    plan: None,
                });
                return Ok(DitfaAccount {
                    api_key: parsed.token,
                    email: user.email,
                    plan: user.plan,
                });
            }
            StatusCode::ACCEPTED => {}
            StatusCode::TOO_MANY_REQUESTS => interval += Duration::from_secs(5),
            StatusCode::BAD_REQUEST | StatusCode::NOT_FOUND | StatusCode::GONE => {
                return Err(DitfaAccountError::Expired);
            }
            _ => return Err(DitfaAccountError::from_status(status, &body)),
        }
        if Instant::now() >= deadline {
            return Err(DitfaAccountError::Expired);
        }
    }
}

/// Checks a pasted key against the Ditfa API before it is saved, so a typo or
/// a plan without API access is reported right away instead of on the first
/// prompt.
pub async fn verify_ditfa_api_key(api_key: &str) -> Result<(), DitfaAccountError> {
    let api_key = api_key.trim();
    if !api_key.starts_with(DITFA_API_KEY_PREFIX) || api_key.len() < 10 {
        return Err(DitfaAccountError::MalformedKey);
    }
    let response = client()
        .get(format!("{}/models", api_base_url()))
        .bearer_auth(api_key)
        .header(DITFA_CLIENT_HEADER, "cli")
        .send()
        .await
        .map_err(network)?;
    let status = response.status();
    if status.is_success() {
        return Ok(());
    }
    let body = response.text().await.map_err(network)?;
    Err(DitfaAccountError::from_status(status, &body))
}

/// Where another AI app (Codex, Claude Code, Antigravity CLI) finds the user's
/// Ditfa models.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DitfaAppGateway {
    /// Base URL ending in `/api/v1`.
    pub base_url: String,
    /// How many tokens the model behind the name `ditfa` can hold, when known.
    pub context_window: Option<u64>,
}

/// Checks that the key works and that a model stands behind the name `ditfa`,
/// so a problem is reported here and not inside the other app.
pub async fn ditfa_app_gateway(api_key: &str) -> Result<DitfaAppGateway, DitfaAccountError> {
    let base_url = api_base_url();
    let response = client()
        .get(format!("{base_url}/codex/models"))
        .bearer_auth(api_key)
        .header(DITFA_CLIENT_HEADER, "cli")
        .send()
        .await
        .map_err(network)?;
    let status = response.status();
    let body = response.text().await.map_err(network)?;
    if !status.is_success() {
        return Err(DitfaAccountError::from_status(status, &body));
    }
    let catalog: Value = serde_json::from_str(&body)
        .map_err(|err| DitfaAccountError::Unexpected(err.to_string()))?;
    let model = catalog["models"]
        .as_array()
        .and_then(|models| models.iter().find(|model| model["slug"] == "ditfa"))
        .ok_or(DitfaAccountError::NoModel)?;
    Ok(DitfaAppGateway {
        base_url,
        context_window: model["context_window"].as_u64(),
    })
}

/// Human-readable plan name, e.g. `pro` → `Pro`.
pub fn ditfa_plan_label(plan: &str) -> String {
    let mut chars = plan.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    #[test]
    fn user_code_is_split_for_reading() {
        assert_eq!(format_user_code("ABCD2345"), "ABCD-2345");
        assert_eq!(format_user_code("SHORT"), "SHORT");
    }

    #[test]
    fn approval_page_lives_on_the_chat_app() {
        assert_eq!(
            verification_url(
                "ABCD2345",
                Some("https://ditfa.com/auth/device?code=ABCD2345")
            ),
            "https://chat.ditfa.com/auth/device?code=ABCD2345"
        );
        assert_eq!(
            verification_url("ABCD2345", None),
            "https://chat.ditfa.com/auth/device?code=ABCD2345"
        );
        assert_eq!(
            verification_url(
                "ABCD2345",
                Some("https://chat.ditfa.com/auth/device?code=ABCD2345")
            ),
            "https://chat.ditfa.com/auth/device?code=ABCD2345"
        );
    }

    #[test]
    fn server_errors_map_to_plain_reasons() {
        assert_eq!(
            DitfaAccountError::from_status(
                StatusCode::FORBIDDEN,
                r#"{"error":{"code":"plan_required","message":"x"}}"#
            ),
            DitfaAccountError::PlanRequired
        );
        assert_eq!(
            DitfaAccountError::from_status(
                StatusCode::UNAUTHORIZED,
                r#"{"error":{"code":"invalid_api_key"}}"#
            ),
            DitfaAccountError::InvalidKey
        );
        assert_eq!(
            DitfaAccountError::from_status(
                StatusCode::TOO_MANY_REQUESTS,
                r#"{"error":"slow_down"}"#
            ),
            DitfaAccountError::RateLimited
        );
    }

    #[tokio::test]
    async fn malformed_keys_are_rejected_without_a_request() {
        assert_eq!(
            verify_ditfa_api_key("sk-not-ditfa").await,
            Err(DitfaAccountError::MalformedKey)
        );
    }

    #[test]
    fn plan_label_is_capitalized() {
        assert_eq!(ditfa_plan_label("pro"), "Pro");
        assert_eq!(ditfa_plan_label(""), "");
    }
}
