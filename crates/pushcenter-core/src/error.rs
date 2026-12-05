// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Brad Stancel

//! Error type for the whole core crate.
//!
//! Errors are shown to users and written to logs, so none of them may carry a
//! session secret or password. HTTP errors are stripped of their URL (the
//! message download URL has the secret in its query string), and API errors
//! keep only Pushover's `errors` strings, never the raw response body.

use thiserror::Error;

pub type Result<T, E = Error> = std::result::Result<T, E>;

#[derive(Debug, Error)]
pub enum Error {
    /// Network or HTTP-level failure talking to the API.
    #[error("network error: {0}")]
    Http(reqwest::Error),

    /// Pushover answered with `status: 0`.
    #[error("Pushover rejected the request (HTTP {http_status}): {}", errors.join("; "))]
    Api {
        http_status: u16,
        errors: Vec<String>,
    },

    /// The session secret or device is no longer accepted: the user has to
    /// sign in again (or re-enable the device on pushover.net).
    #[error("the Pushover session is no longer valid; sign in again")]
    SessionInvalid,

    /// The response could not be understood.
    #[error("unexpected response from Pushover: {0}")]
    Protocol(String),

    /// Input rejected before anything was sent.
    #[error("invalid input: {0}")]
    InvalidInput(String),

    #[error("WebSocket error: {0}")]
    WebSocket(Box<tokio_tungstenite::tungstenite::Error>),

    #[error("message database error: {0}")]
    Store(#[from] rusqlite::Error),

    #[error("keyring error: {0}")]
    Keyring(String),

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

impl From<reqwest::Error> for Error {
    fn from(e: reqwest::Error) -> Self {
        // The URL can contain `secret=...`; never let it reach a log line.
        Error::Http(e.without_url())
    }
}

#[cfg(target_os = "linux")]
impl From<oo7::Error> for Error {
    fn from(e: oo7::Error) -> Self {
        Error::Keyring(e.to_string())
    }
}

#[cfg(not(target_os = "linux"))]
impl From<keyring::Error> for Error {
    fn from(e: keyring::Error) -> Self {
        Error::Keyring(e.to_string())
    }
}

impl From<tokio_tungstenite::tungstenite::Error> for Error {
    fn from(e: tokio_tungstenite::tungstenite::Error) -> Self {
        Error::WebSocket(Box::new(e))
    }
}

impl Error {
    /// True when retrying later might succeed (network trouble, server
    /// errors). False when the user has to do something first.
    pub fn is_transient(&self) -> bool {
        match self {
            Error::Http(_) | Error::WebSocket(_) | Error::Io(_) => true,
            Error::Api { http_status, .. } => *http_status >= 500 || *http_status == 429,
            Error::Protocol(_) => true,
            Error::SessionInvalid
            | Error::InvalidInput(_)
            | Error::Store(_)
            | Error::Keyring(_) => false,
        }
    }
}
