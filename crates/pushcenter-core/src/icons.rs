// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Brad Stancel

//! On-disk cache of application icons.
//!
//! Pushover asks clients to cache icons rather than download them each time.
//! Icons are stored as `<dir>/<icon name>.png`, by default under
//! `$XDG_CACHE_HOME/pushcenter/icons`. When an application changes its icon,
//! its messages carry a new icon name, so entries never go stale.

use crate::api::ApiClient;
use crate::error::{Error, Result};
use crate::model::is_safe_token;
use std::path::{Path, PathBuf};

#[derive(Clone)]
pub struct IconCache {
    dir: PathBuf,
    api: ApiClient,
}

impl IconCache {
    /// `$XDG_CACHE_HOME/pushcenter/icons`.
    pub fn default_dir() -> Option<PathBuf> {
        dirs::cache_dir().map(|d| d.join("pushcenter").join("icons"))
    }

    pub fn new(dir: impl Into<PathBuf>, api: ApiClient) -> Self {
        Self {
            dir: dir.into(),
            api,
        }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Path of a cached icon, if it has been downloaded.
    pub fn cached(&self, icon: &str) -> Option<PathBuf> {
        if !is_safe_token(icon) {
            return None;
        }
        let path = self.dir.join(format!("{icon}.png"));
        path.is_file().then_some(path)
    }

    /// Path of the icon, downloading it first if needed.
    pub async fn ensure(&self, icon: &str) -> Result<PathBuf> {
        if !is_safe_token(icon) {
            return Err(Error::InvalidInput(
                "icon name has unexpected characters".into(),
            ));
        }
        if let Some(path) = self.cached(icon) {
            return Ok(path);
        }
        let bytes = self.api.fetch_icon(icon).await?;
        if !bytes.starts_with(b"\x89PNG") {
            return Err(Error::Protocol(format!("icon {icon} is not a PNG")));
        }
        tokio::fs::create_dir_all(&self.dir).await?;
        let path = self.dir.join(format!("{icon}.png"));
        // Write then rename so a reader never sees half a file.
        let tmp = self.dir.join(format!(".{icon}.png.part"));
        tokio::fs::write(&tmp, &bytes).await?;
        tokio::fs::rename(&tmp, &path).await?;
        Ok(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use url::Url;
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    #[tokio::test]
    async fn downloads_once_then_serves_from_disk() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/icons/appIcon1.png"))
            .respond_with(
                ResponseTemplate::new(200).set_body_bytes(b"\x89PNG\r\n\x1a\nrest".to_vec()),
            )
            .expect(1)
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/icons/notpng.png"))
            .respond_with(ResponseTemplate::new(200).set_body_string("<html>"))
            .mount(&server)
            .await;
        let api =
            ApiClient::with_base(Url::parse(&format!("{}/1/", server.uri())).unwrap()).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let cache = IconCache::new(dir.path().join("icons"), api);

        assert!(cache.cached("appIcon1").is_none());
        let p = cache.ensure("appIcon1").await.unwrap();
        assert_eq!(
            cache.ensure("appIcon1").await.unwrap(),
            p,
            "second call is cached"
        );
        assert_eq!(cache.cached("appIcon1"), Some(p));

        assert!(cache.ensure("notpng").await.is_err());
        assert!(cache.cached("notpng").is_none());
        assert!(cache.ensure("../x").await.is_err());
        assert!(cache.cached("../x").is_none());
    }
}
