// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Brad Stancel

//! Where the [`Session`] lives.
//!
//! [`KeyringStore`] keeps it in the Secret Service (GNOME Keyring, KWallet)
//! through `oo7`, which also works inside a Flatpak via the secret portal.
//! Nothing is written to disk by PushCenter itself. [`MemoryStore`] is for
//! tests.

use crate::error::{Error, Result};
use crate::model::Session;
use std::future::Future;
use std::sync::Mutex;

/// Keyring attributes identifying PushCenter's item.
const ATTRIBUTES: [(&str, &str); 2] = [("application", "pushcenter"), ("kind", "session")];
const LABEL: &str = "PushCenter – Pushover Open Client session";

pub trait CredentialStore: Send + Sync {
    fn load(&self) -> impl Future<Output = Result<Option<Session>>> + Send;
    fn save(&self, session: &Session) -> impl Future<Output = Result<()>> + Send;
    fn clear(&self) -> impl Future<Output = Result<()>> + Send;
}

pub struct KeyringStore {
    keyring: oo7::Keyring,
}

impl KeyringStore {
    /// Connect to the user's keyring (Secret Service, or the portal when
    /// sandboxed).
    pub async fn connect() -> Result<Self> {
        Ok(Self {
            keyring: oo7::Keyring::new().await?,
        })
    }
}

impl CredentialStore for KeyringStore {
    async fn load(&self) -> Result<Option<Session>> {
        let items = self.keyring.search_items(&ATTRIBUTES).await?;
        let Some(item) = items.into_iter().next() else {
            return Ok(None);
        };
        if item.is_locked().await? {
            item.unlock().await?;
        }
        let secret = item.secret().await?;
        let session: Session = serde_json::from_slice(&secret).map_err(|_| {
            Error::Protocol("the PushCenter keyring entry is unreadable; sign in again".into())
        })?;
        Ok(Some(session))
    }

    async fn save(&self, session: &Session) -> Result<()> {
        let json = serde_json::to_string(session)
            .map_err(|e| Error::Protocol(format!("cannot encode session: {e}")))?;
        self.keyring
            .create_item(LABEL, &ATTRIBUTES, oo7::Secret::text(json), true)
            .await?;
        Ok(())
    }

    async fn clear(&self) -> Result<()> {
        self.keyring.delete(&ATTRIBUTES).await?;
        Ok(())
    }
}

/// In-process store for tests and dry runs.
#[derive(Default)]
pub struct MemoryStore(Mutex<Option<Session>>);

impl CredentialStore for MemoryStore {
    async fn load(&self) -> Result<Option<Session>> {
        Ok(self.0.lock().expect("poisoned").clone())
    }

    async fn save(&self, session: &Session) -> Result<()> {
        *self.0.lock().expect("poisoned") = Some(session.clone());
        Ok(())
    }

    async fn clear(&self) -> Result<()> {
        *self.0.lock().expect("poisoned") = None;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn memory_store_round_trip() {
        let s = MemoryStore::default();
        assert!(s.load().await.unwrap().is_none());
        let session = Session {
            secret: "s".into(),
            device_id: "d".into(),
            device_name: "n".into(),
        };
        s.save(&session).await.unwrap();
        assert_eq!(s.load().await.unwrap(), Some(session));
        s.clear().await.unwrap();
        assert!(s.load().await.unwrap().is_none());
    }
}
