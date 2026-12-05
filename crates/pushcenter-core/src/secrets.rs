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

/// Keyring attributes identifying PushCenter's item (Secret Service).
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
const ATTRIBUTES: [(&str, &str); 2] = [("application", "pushcenter"), ("kind", "session")];
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
const LABEL: &str = "PushCenter – Pushover Open Client session";

pub trait CredentialStore: Send + Sync {
    fn load(&self) -> impl Future<Output = Result<Option<Session>>> + Send;
    fn save(&self, session: &Session) -> impl Future<Output = Result<()>> + Send;
    fn clear(&self) -> impl Future<Output = Result<()>> + Send;
}

#[cfg(target_os = "linux")]
pub use linux::KeyringStore;
#[cfg(not(target_os = "linux"))]
pub use native::KeyringStore;

fn decode(bytes: &[u8]) -> Result<Session> {
    serde_json::from_slice(bytes).map_err(|_| {
        Error::Protocol("the PushCenter keyring entry is unreadable; sign in again".into())
    })
}

fn encode(session: &Session) -> Result<String> {
    serde_json::to_string(session)
        .map_err(|e| Error::Protocol(format!("cannot encode session: {e}")))
}

/// Linux: Secret Service (GNOME Keyring, KWallet) or the Flatpak portal.
#[cfg(target_os = "linux")]
mod linux {
    use super::*;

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
            Ok(Some(decode(&secret)?))
        }

        async fn save(&self, session: &Session) -> Result<()> {
            self.keyring
                .create_item(
                    LABEL,
                    &ATTRIBUTES,
                    oo7::Secret::text(encode(session)?),
                    true,
                )
                .await?;
            Ok(())
        }

        async fn clear(&self) -> Result<()> {
            self.keyring.delete(&ATTRIBUTES).await?;
            Ok(())
        }
    }
}

/// macOS Keychain / Windows Credential Manager through the `keyring`
/// crate. Its calls block, so they run on Tokio's blocking pool.
#[cfg(not(target_os = "linux"))]
mod native {
    use super::*;

    const SERVICE: &str = "io.github.stancel.PushCenter";
    const ACCOUNT: &str = "session";

    pub struct KeyringStore;

    impl KeyringStore {
        pub async fn connect() -> Result<Self> {
            Ok(Self)
        }
    }

    /// Run a keyring call on the blocking pool. The outer error is the
    /// task failing; the inner one is the keyring's own answer.
    async fn blocking<T: Send + 'static>(
        f: impl FnOnce(&keyring::Entry) -> keyring::Result<T> + Send + 'static,
    ) -> Result<keyring::Result<T>> {
        tokio::task::spawn_blocking(move || {
            let entry = keyring::Entry::new(SERVICE, ACCOUNT)?;
            f(&entry)
        })
        .await
        .map_err(|e| Error::Keyring(e.to_string()))
    }

    impl CredentialStore for KeyringStore {
        async fn load(&self) -> Result<Option<Session>> {
            match blocking(|e| e.get_password()).await? {
                Ok(json) => Ok(Some(decode(json.as_bytes())?)),
                Err(keyring::Error::NoEntry) => Ok(None),
                Err(e) => Err(e.into()),
            }
        }

        async fn save(&self, session: &Session) -> Result<()> {
            let json = encode(session)?;
            Ok(blocking(move |e| e.set_password(&json)).await??)
        }

        async fn clear(&self) -> Result<()> {
            match blocking(|e| e.delete_credential()).await? {
                Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
                Err(e) => Err(e.into()),
            }
        }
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
