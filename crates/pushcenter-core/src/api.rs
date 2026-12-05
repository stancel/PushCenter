// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Brad Stancel

//! HTTPS client for the Pushover Open Client API.
//!
//! <https://pushover.net/api/client>. Every call sends [`crate::USER_AGENT`].
//! Responses carry `status: 1` on success; anything else becomes
//! [`Error::Api`] holding only Pushover's `errors` strings (never the body,
//! which on login contains the session secret).

use crate::error::{Error, Result};
use crate::model::{Message, Session, is_safe_token, is_valid_device_name};
use bytes::Bytes;
use reqwest::StatusCode;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::time::Duration;
use url::Url;

/// Production API base. Paths below are joined onto it.
pub const DEFAULT_API_BASE: &str = "https://api.pushover.net/1/";

/// Result of a login attempt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoginOutcome {
    /// Logged in. `secret` is the session secret; store it, drop the password.
    LoggedIn { secret: String },
    /// The account has two-factor authentication: ask for the current code
    /// and call [`ApiClient::login`] again with it.
    TwoFactorRequired,
}

#[derive(Clone)]
pub struct ApiClient {
    http: reqwest::Client,
    base: Url,
}

#[derive(Deserialize)]
struct LoginResponse {
    secret: String,
}

#[derive(Deserialize)]
struct DeviceResponse {
    id: String,
}

#[derive(Deserialize)]
struct MessagesResponse {
    #[serde(default)]
    messages: Vec<Message>,
}

#[derive(Deserialize)]
struct Empty {}

impl ApiClient {
    /// Client for the production API.
    pub fn new() -> Result<Self> {
        Self::with_base(Url::parse(DEFAULT_API_BASE).expect("valid default URL"))
    }

    /// Client for another base URL (tests, or a debugging proxy). The base
    /// must end in `/` so relative paths join under it.
    pub fn with_base(mut base: Url) -> Result<Self> {
        if !base.path().ends_with('/') {
            base.set_path(&format!("{}/", base.path()));
        }
        let http = reqwest::Client::builder()
            .user_agent(crate::USER_AGENT)
            .connect_timeout(Duration::from_secs(15))
            .timeout(Duration::from_secs(60))
            .build()?;
        Ok(Self { http, base })
    }

    pub fn base(&self) -> &Url {
        &self.base
    }

    fn url(&self, path: &str) -> Result<Url> {
        self.base
            .join(path)
            .map_err(|e| Error::InvalidInput(format!("bad API path {path:?}: {e}")))
    }

    /// `POST users/login.json`. Pass `twofa` on the second attempt after
    /// [`LoginOutcome::TwoFactorRequired`].
    pub async fn login(
        &self,
        email: &str,
        password: &str,
        twofa: Option<&str>,
    ) -> Result<LoginOutcome> {
        let mut form = vec![("email", email), ("password", password)];
        if let Some(code) = twofa {
            form.push(("twofa", code));
        }
        let resp = self
            .http
            .post(self.url("users/login.json")?)
            .form(&form)
            .send()
            .await?;
        if resp.status() == StatusCode::PRECONDITION_FAILED {
            return Ok(LoginOutcome::TwoFactorRequired);
        }
        let r: LoginResponse = parse(resp).await?;
        Ok(LoginOutcome::LoggedIn { secret: r.secret })
    }

    /// `POST devices.json` with `os=O`. Returns the new device id.
    pub async fn register_device(&self, secret: &str, name: &str) -> Result<String> {
        if !is_valid_device_name(name) {
            return Err(Error::InvalidInput(format!(
                "device name {name:?} must be 1-25 characters of A-Z, a-z, 0-9, _ or -"
            )));
        }
        let resp = self
            .http
            .post(self.url("devices.json")?)
            .form(&[("secret", secret), ("name", name), ("os", "O")])
            .send()
            .await?;
        let r: DeviceResponse = parse(resp).await?;
        if !is_safe_token(&r.id) {
            return Err(Error::Protocol(
                "device id has unexpected characters".into(),
            ));
        }
        Ok(r.id)
    }

    /// `GET messages.json`: every message still waiting for this device.
    pub async fn download_messages(&self, session: &Session) -> Result<Vec<Message>> {
        let resp = self
            .http
            .get(self.url("messages.json")?)
            .query(&[
                ("secret", session.secret.as_str()),
                ("device_id", session.device_id.as_str()),
            ])
            .send()
            .await?;
        let mut r: MessagesResponse = parse(resp).await?;
        r.messages.sort_by_key(|m| m.id);
        Ok(r.messages)
    }

    /// `POST devices/<id>/update_highest_message.json`: permanently delete
    /// this device's messages up to and including `highest_id`.
    pub async fn delete_through(&self, session: &Session, highest_id: u64) -> Result<()> {
        let device = safe(&session.device_id, "device id")?;
        let resp = self
            .http
            .post(self.url(&format!("devices/{device}/update_highest_message.json"))?)
            .form(&[
                ("secret", session.secret.as_str()),
                ("message", highest_id.to_string().as_str()),
            ])
            .send()
            .await?;
        parse::<Empty>(resp).await.map(|_| ())
    }

    /// `POST receipts/<receipt>/acknowledge.json`: acknowledge an
    /// emergency-priority message. This stops retries on every device.
    pub async fn acknowledge(&self, secret: &str, receipt: &str) -> Result<()> {
        let receipt = safe(receipt, "receipt")?;
        let resp = self
            .http
            .post(self.url(&format!("receipts/{receipt}/acknowledge.json"))?)
            .form(&[("secret", secret)])
            .send()
            .await?;
        parse::<Empty>(resp).await.map(|_| ())
    }

    /// Download an application icon PNG. Callers must cache it: Pushover
    /// asks clients not to fetch it repeatedly.
    pub async fn fetch_icon(&self, icon: &str) -> Result<Bytes> {
        let icon = safe(icon, "icon name")?;
        // Icons live beside the versioned API: /icons/<name>.png
        let resp = self
            .http
            .get(self.url(&format!("../icons/{icon}.png"))?)
            .send()
            .await?;
        if !resp.status().is_success() {
            return Err(Error::Api {
                http_status: resp.status().as_u16(),
                errors: vec![format!("icon {icon} not available")],
            });
        }
        Ok(resp.bytes().await?)
    }
}

fn safe<'a>(value: &'a str, what: &str) -> Result<&'a str> {
    if is_safe_token(value) {
        Ok(value)
    } else {
        Err(Error::InvalidInput(format!(
            "{what} has unexpected characters"
        )))
    }
}

/// Decode a Pushover JSON response, mapping `status != 1` to an error.
async fn parse<T: DeserializeOwned>(resp: reqwest::Response) -> Result<T> {
    let http_status = resp.status();
    let body = resp.bytes().await?;
    let value: Value = serde_json::from_slice(&body).map_err(|_| {
        Error::Protocol(format!(
            "HTTP {} with a non-JSON body ({} bytes)",
            http_status.as_u16(),
            body.len()
        ))
    })?;
    if value.get("status").and_then(Value::as_i64) == Some(1) {
        return serde_json::from_value(value)
            .map_err(|e| Error::Protocol(format!("unexpected response shape: {e}")));
    }
    let errors = collect_errors(value.get("errors"));
    // Observed from the live API: HTTP 403 with
    // {"secret":"invalid","errors":["secret is invalid"],"status":0}
    let flagged_invalid = ["secret", "device"]
        .iter()
        .any(|k| value.get(*k).and_then(Value::as_str) == Some("invalid"));
    if flagged_invalid || looks_like_invalid_session(http_status, &errors) {
        return Err(Error::SessionInvalid);
    }
    Err(Error::Api {
        http_status: http_status.as_u16(),
        errors,
    })
}

/// Pushover sends `errors` as either `["..."]` or `{"field": ["..."]}`.
fn collect_errors(v: Option<&Value>) -> Vec<String> {
    let mut out = Vec::new();
    match v {
        Some(Value::Array(items)) => {
            out.extend(items.iter().map(value_text));
        }
        Some(Value::Object(map)) => {
            for (field, msgs) in map {
                match msgs {
                    Value::Array(items) => {
                        out.extend(items.iter().map(|m| format!("{field} {}", value_text(m))))
                    }
                    other => out.push(format!("{field} {}", value_text(other))),
                }
            }
        }
        Some(other) => out.push(value_text(other)),
        None => {}
    }
    if out.is_empty() {
        out.push("no error detail given".into());
    }
    out
}

fn value_text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

/// The Open Client docs do not specify how a revoked secret or disabled
/// device is reported, so recognise it by status code and wording.
fn looks_like_invalid_session(status: StatusCode, errors: &[String]) -> bool {
    if status == StatusCode::UNAUTHORIZED || status == StatusCode::FORBIDDEN {
        return true;
    }
    errors.iter().any(|e| {
        let e = e.to_ascii_lowercase();
        (e.contains("secret") || e.contains("device") || e.contains("session"))
            && (e.contains("invalid") || e.contains("not found") || e.contains("disabled"))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn errors_array_and_object_forms() {
        assert_eq!(
            collect_errors(Some(&json!(["invalid email and/or password"]))),
            vec!["invalid email and/or password"]
        );
        assert_eq!(
            collect_errors(Some(&json!({"name": ["has already been taken"]}))),
            vec!["name has already been taken"]
        );
        assert_eq!(collect_errors(None), vec!["no error detail given"]);
    }

    #[test]
    fn invalid_session_detection() {
        assert!(looks_like_invalid_session(StatusCode::UNAUTHORIZED, &[]));
        assert!(looks_like_invalid_session(
            StatusCode::BAD_REQUEST,
            &["secret is invalid".into()]
        ));
        assert!(!looks_like_invalid_session(
            StatusCode::BAD_REQUEST,
            &["name has already been taken".into()]
        ));
    }
}
