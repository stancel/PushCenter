// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Brad Stancel

//! The receive loop: catch up, listen, sync, reconnect.
//!
//! 1. **Catch-up.** Download what is waiting, store it, delete it from the
//!    server. Reported as [`EngineEvent::CaughtUp`] so a UI can add it to
//!    history without a burst of popups (Pushover's recommendation).
//! 2. **Listen** on the WebSocket. Each `!` triggers a sync whose new
//!    messages are reported as [`EngineEvent::NewMessages`].
//! 3. **Reconnect** with exponential backoff on drops and timeouts, at once
//!    on `R`, and never on `E`/`A` or an invalid session: those stop the
//!    loop with a [`StopReason`] the UI must show the user.
//!
//! A sync stores messages *before* deleting them from Pushover, so a crash
//! between the two only means the next sync sees duplicates, which the
//! store ignores. Nothing is lost.
//!
//! To stop the engine, drop the [`Engine::run`] future (e.g. in a
//! `tokio::select!` with a shutdown signal).

use crate::api::ApiClient;
use crate::backoff::Backoff;
use crate::error::{Error, Result};
use crate::icons::IconCache;
use crate::model::{Message, Session};
use crate::push::{self, PushConnection, PushEvent, SessionEnd};
use crate::store::Store;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::mpsc::UnboundedSender;

/// The store shared between the engine and a UI.
pub type SharedStore = Arc<Mutex<Store>>;

/// What the engine reports while running.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EngineEvent {
    /// Messages that were already waiting at startup. Stored as unread;
    /// do not raise a popup for each.
    CaughtUp(Vec<Message>),
    /// Messages that just arrived. Notify the user.
    NewMessages(Vec<Message>),
    /// WebSocket connected and login sent.
    Connected,
    /// Connection lost or a call failed; retrying after `retry_in`.
    Disconnected { reason: String, retry_in: Duration },
}

/// Why [`Engine::run`] returned. The user has to act before restarting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StopReason {
    /// Secret revoked or device removed: sign in again.
    SessionInvalid,
    /// Server sent `E`: sign in again or re-enable the device on pushover.net.
    PermanentError,
    /// Server sent `A`: this device was logged in from another session.
    LoggedInElsewhere,
    /// An error retrying cannot fix (database, invalid data).
    Fatal(String),
}

#[derive(Debug, Clone)]
pub struct EngineConfig {
    pub push_url: String,
    pub keepalive_timeout: Duration,
    pub backoff: Backoff,
    /// Delay before reconnecting after an `R` frame.
    pub reload_delay: Duration,
}

impl Default for EngineConfig {
    fn default() -> Self {
        Self {
            push_url: push::DEFAULT_PUSH_URL.to_string(),
            keepalive_timeout: push::DEFAULT_KEEPALIVE_TIMEOUT,
            backoff: Backoff::default(),
            reload_delay: Duration::from_secs(1),
        }
    }
}

pub struct Engine {
    api: ApiClient,
    store: SharedStore,
    session: Session,
    config: EngineConfig,
    events: UnboundedSender<EngineEvent>,
    icons: Option<IconCache>,
}

impl Engine {
    pub fn new(
        api: ApiClient,
        store: SharedStore,
        session: Session,
        config: EngineConfig,
        events: UnboundedSender<EngineEvent>,
    ) -> Self {
        Self {
            api,
            store,
            session,
            config,
            events,
            icons: None,
        }
    }

    /// Download each new message's app icon into `cache` before reporting
    /// it, so notifications can show the icon. Icon failures are ignored.
    pub fn with_icon_cache(mut self, cache: IconCache) -> Self {
        self.icons = Some(cache);
        self
    }

    async fn fetch_icons(&self, messages: &[Message]) {
        let Some(cache) = &self.icons else { return };
        let mut names: Vec<&str> = messages.iter().filter_map(|m| m.icon.as_deref()).collect();
        names.sort_unstable();
        names.dedup();
        for name in names {
            if let Err(e) = cache.ensure(name).await {
                tracing::debug!(icon = name, error = %e, "icon not cached");
            }
        }
    }

    pub fn store(&self) -> &SharedStore {
        &self.store
    }

    fn emit(&self, e: EngineEvent) {
        // A closed receiver just means nobody is listening any more.
        let _ = self.events.send(e);
    }

    /// Download, store, then delete from the server. Returns messages not
    /// seen before.
    pub async fn sync(&self) -> Result<Vec<Message>> {
        let messages = self.api.download_messages(&self.session).await?;
        let Some(highest) = messages.iter().map(|m| m.id).max() else {
            return Ok(Vec::new());
        };
        let fresh = self
            .store
            .lock()
            .expect("store mutex poisoned")
            .insert_new(&messages)?;
        self.api.delete_through(&self.session, highest).await?;
        tracing::debug!(downloaded = messages.len(), new = fresh.len(), "synced");
        Ok(fresh)
    }

    /// Acknowledge an emergency-priority message by local id. Stops its
    /// retries on every device and marks it read here.
    pub async fn acknowledge(&self, id: u64) -> Result<()> {
        let receipt = {
            let store = self.store.lock().expect("store mutex poisoned");
            let stored = store
                .get(id)?
                .ok_or_else(|| Error::InvalidInput(format!("no message with id {id}")))?;
            stored.message.receipt.ok_or_else(|| {
                Error::InvalidInput(format!("message {id} is not an emergency message"))
            })?
        };
        self.api.acknowledge(&self.session.secret, &receipt).await?;
        self.store
            .lock()
            .expect("store mutex poisoned")
            .set_acked(id)?;
        Ok(())
    }

    /// Run until the session can no longer be used. Network trouble is
    /// retried forever with backoff.
    pub async fn run(&self) -> StopReason {
        let mut backoff = self.config.backoff.clone();

        // 1. Catch-up.
        loop {
            match self.sync().await {
                Ok(msgs) => {
                    if !msgs.is_empty() {
                        self.fetch_icons(&msgs).await;
                        self.emit(EngineEvent::CaughtUp(msgs));
                    }
                    break;
                }
                Err(e) => {
                    if let Some(stop) = stop_for(&e) {
                        return stop;
                    }
                    self.wait(&mut backoff, format!("catch-up failed: {e}"))
                        .await;
                }
            }
        }
        backoff.reset();

        // 2. Listen, 3. reconnect.
        let mut resync = false;
        loop {
            let mut conn = match PushConnection::connect(
                &self.config.push_url,
                &self.session,
                self.config.keepalive_timeout,
            )
            .await
            {
                Ok(c) => c,
                Err(e) => {
                    self.wait(&mut backoff, format!("cannot connect: {e}"))
                        .await;
                    resync = true;
                    continue;
                }
            };
            self.emit(EngineEvent::Connected);

            // Messages may have arrived while we were not connected.
            let mut outcome = if resync {
                self.sync_and_emit().await
            } else {
                Ok(())
            };

            let end = loop {
                if let Err(e) = outcome {
                    break Err(e);
                }
                match conn.next_event().await {
                    Ok(PushEvent::NewMessages) => outcome = self.sync_and_emit().await,
                    Ok(PushEvent::Ended(end)) => break Ok(end),
                    Err(e) => break Err(e),
                }
            };
            if conn.is_healthy() {
                backoff.reset();
            }
            resync = true;

            match end {
                Ok(SessionEnd::Reload) => {
                    tracing::info!("server asked for a reconnect");
                    tokio::time::sleep(self.config.reload_delay).await;
                }
                Ok(SessionEnd::PermanentError) => return StopReason::PermanentError,
                Ok(SessionEnd::LoggedInElsewhere) => return StopReason::LoggedInElsewhere,
                Ok(other @ (SessionEnd::Closed | SessionEnd::KeepAliveTimeout)) => {
                    self.wait(&mut backoff, format!("connection ended: {other:?}"))
                        .await;
                }
                Err(e) => {
                    if let Some(stop) = stop_for(&e) {
                        return stop;
                    }
                    self.wait(&mut backoff, format!("connection error: {e}"))
                        .await;
                }
            }
        }
    }

    async fn sync_and_emit(&self) -> Result<()> {
        let fresh = self.sync().await?;
        if !fresh.is_empty() {
            self.fetch_icons(&fresh).await;
            self.emit(EngineEvent::NewMessages(fresh));
        }
        Ok(())
    }

    async fn wait(&self, backoff: &mut Backoff, reason: String) {
        let retry_in = backoff.next_delay();
        tracing::warn!(%reason, ?retry_in, "retrying");
        self.emit(EngineEvent::Disconnected { reason, retry_in });
        tokio::time::sleep(retry_in).await;
    }
}

/// Errors that end the run instead of being retried.
fn stop_for(e: &Error) -> Option<StopReason> {
    match e {
        Error::SessionInvalid => Some(StopReason::SessionInvalid),
        e if e.is_transient() => None,
        e => Some(StopReason::Fatal(e.to_string())),
    }
}
