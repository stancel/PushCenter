// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Brad Stancel

//! Core of PushCenter – Desktop Push Notifications, an unofficial Pushover
//! Open Client (not released or supported by Pushover).
//!
//! This crate has no UI. It provides:
//!
//! - [`api`]: the HTTPS calls of the Open Client API (login, device
//!   registration, message download and deletion, emergency receipts, icons);
//! - [`push`]: the real-time WebSocket connection that signals new messages;
//! - [`store`]: the local SQLite message history with read state;
//! - [`secrets`]: session secret and device id storage in the desktop keyring;
//! - [`engine`]: the loop that ties these together, with reconnect and backoff.
//!
//! Protocol reference: <https://pushover.net/api/client>

pub mod api;
pub mod backoff;
pub mod engine;
pub mod error;
pub mod icons;
pub mod model;
pub mod push;
pub mod secrets;
pub mod store;

pub use api::{ApiClient, LoginOutcome};
pub use engine::{Engine, EngineEvent, StopReason};
pub use error::{Error, Result};
pub use model::{Message, Session};
pub use store::{Query, Store, StoredMessage};

/// `User-Agent` sent on every request, as Pushover's API guidelines require.
pub const USER_AGENT: &str = concat!(
    "PushCenter/",
    env!("CARGO_PKG_VERSION"),
    " (unofficial Pushover Open Client; Linux; +https://github.com/stancel/PushCenter)"
);
