// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Brad Stancel

//! Data types shared by the API, the store and the UI.

use serde::{Deserialize, Deserializer, Serialize};
use std::fmt;

/// Emergency priority. Messages at or above this must be acknowledged.
pub const PRIORITY_EMERGENCY: i8 = 2;

/// One Pushover message as delivered to this device.
///
/// Field meanings follow <https://pushover.net/api/client#download>. Unknown
/// fields are ignored; missing optional fields take their defaults.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Message {
    /// Unique per device; also the delete cursor.
    pub id: u64,
    /// Same for every device on the account that received this message.
    #[serde(default)]
    pub umid: u64,
    #[serde(default, deserialize_with = "empty_as_none")]
    pub title: Option<String>,
    #[serde(default)]
    pub message: String,
    /// Name of the sending application (not necessarily unique).
    #[serde(default)]
    pub app: String,
    /// Unique id of the sending application.
    #[serde(default)]
    pub aid: u64,
    /// Icon name; image at `https://api.pushover.net/icons/<icon>.png`.
    #[serde(default, deserialize_with = "empty_as_none")]
    pub icon: Option<String>,
    /// Unix time the message was sent (may be overridden by the sender).
    #[serde(default)]
    pub date: i64,
    #[serde(default)]
    pub priority: i8,
    #[serde(default, deserialize_with = "empty_as_none")]
    pub sound: Option<String>,
    #[serde(default, deserialize_with = "empty_as_none")]
    pub url: Option<String>,
    #[serde(default, deserialize_with = "empty_as_none")]
    pub url_title: Option<String>,
    /// Emergency messages only: already acknowledged somewhere.
    #[serde(default, deserialize_with = "int_bool")]
    pub acked: bool,
    /// Emergency messages only: receipt code used to acknowledge.
    #[serde(default, deserialize_with = "empty_as_none")]
    pub receipt: Option<String>,
    /// `message` contains Pushover's HTML subset rather than plain text.
    #[serde(default, deserialize_with = "int_bool")]
    pub html: bool,
}

impl Message {
    /// Title to show: the message title, or the app name when there is none.
    pub fn display_title(&self) -> &str {
        match &self.title {
            Some(t) => t,
            None if !self.app.is_empty() => &self.app,
            None => "Notification",
        }
    }

    /// Emergency-priority and not yet acknowledged.
    pub fn needs_ack(&self) -> bool {
        self.priority >= PRIORITY_EMERGENCY && !self.acked && self.receipt.is_some()
    }
}

/// What this device needs to talk to Pushover. Stored in the keyring only.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Session {
    /// User session secret from `users/login`. Treat like a password.
    pub secret: String,
    /// Open Client device id from `devices`.
    pub device_id: String,
    /// The device name chosen at registration (shown on pushover.net).
    pub device_name: String,
}

impl fmt::Debug for Session {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Session")
            .field("secret", &"<redacted>")
            .field("device_id", &"<redacted>")
            .field("device_name", &self.device_name)
            .finish()
    }
}

/// Pushover device names: `[A-Za-z0-9_-]`, 1 to 25 characters.
pub fn is_valid_device_name(name: &str) -> bool {
    (1..=25).contains(&name.len())
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// Ids, receipts and icon names are put into URL paths; only allow the
/// characters Pushover uses so nothing can rewrite the path.
pub(crate) fn is_safe_token(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 128
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

fn empty_as_none<'de, D: Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    let v: Option<String> = Option::deserialize(d)?;
    Ok(v.filter(|s| !s.is_empty()))
}

fn int_bool<'de, D: Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum IntBool {
        Int(i64),
        Bool(bool),
        Str(String),
    }
    Ok(match Option::<IntBool>::deserialize(d)? {
        None => false,
        Some(IntBool::Int(i)) => i != 0,
        Some(IntBool::Bool(b)) => b,
        Some(IntBool::Str(s)) => !(s.is_empty() || s == "0" || s.eq_ignore_ascii_case("false")),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_documented_message_shape() {
        let json = r#"{"id":380698969174458372,"id_str":"380698969174458372",
            "message":"test","app":"Pushover","aid":380698715771387905,
            "icon":"default","date":1409605795,"priority":0,"acked":0,
            "umid":380699115203346437,"title":"","html":1,"future_field":"x"}"#;
        let m: Message = serde_json::from_str(json).unwrap();
        assert_eq!(m.id, 380698969174458372);
        assert_eq!(m.umid, 380699115203346437);
        assert_eq!(m.title, None, "empty title becomes None");
        assert_eq!(m.display_title(), "Pushover");
        assert!(m.html);
        assert!(!m.acked);
        assert!(!m.needs_ack());
    }

    #[test]
    fn emergency_needs_ack_until_acked() {
        let mut m: Message = serde_json::from_str(
            r#"{"id":1,"message":"down","priority":2,"receipt":"r1","acked":0}"#,
        )
        .unwrap();
        assert!(m.needs_ack());
        m.acked = true;
        assert!(!m.needs_ack());
    }

    #[test]
    fn session_debug_hides_secrets() {
        let s = Session {
            secret: "supersecretvalue".into(),
            device_id: "devid123".into(),
            device_name: "desk".into(),
        };
        let dbg = format!("{s:?}");
        assert!(!dbg.contains("supersecretvalue"));
        assert!(!dbg.contains("devid123"));
        assert!(dbg.contains("desk"));
    }

    #[test]
    fn device_names() {
        assert!(is_valid_device_name("pushcenter-cybertron"));
        assert!(is_valid_device_name("a_b-C9"));
        assert!(!is_valid_device_name(""));
        assert!(!is_valid_device_name("has space"));
        assert!(!is_valid_device_name("x".repeat(26).as_str()));
    }

    #[test]
    fn safe_tokens_reject_path_tricks() {
        assert!(is_safe_token("abcXYZ019_-"));
        assert!(!is_safe_token("../etc"));
        assert!(!is_safe_token("a/b"));
        assert!(!is_safe_token("a?b=c"));
        assert!(!is_safe_token(""));
    }
}
