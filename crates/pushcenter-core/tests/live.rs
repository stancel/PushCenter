// SPDX-License-Identifier: GPL-3.0-or-later
//! Checks against the real Pushover servers using an obviously fake session.
//! They need network access, send no account data, and are skipped by
//! default. Run with:
//!
//!     cargo test -p pushcenter-core --test live -- --ignored

use pushcenter_core::push::{PushConnection, PushEvent, SessionEnd};
use pushcenter_core::{ApiClient, Error, Session};
use std::time::Duration;

fn fake() -> Session {
    Session {
        secret: "pushcenterFakeSecretForLiveTest".into(),
        device_id: "pushcenterFakeDevice".into(),
        device_name: "pushcenter-livetest".into(),
    }
}

#[tokio::test]
#[ignore = "talks to api.pushover.net"]
async fn live_api_rejects_fake_session_as_invalid() {
    let api = ApiClient::new().unwrap();
    let err = api.download_messages(&fake()).await.unwrap_err();
    assert!(matches!(err, Error::SessionInvalid), "{err:?}");
    let err = api.delete_through(&fake(), 1).await.unwrap_err();
    assert!(matches!(err, Error::SessionInvalid), "{err:?}");
}

#[tokio::test]
#[ignore = "talks to client.pushover.net"]
async fn live_websocket_rejects_fake_login() {
    let mut conn = PushConnection::connect(
        pushcenter_core::push::DEFAULT_PUSH_URL,
        &fake(),
        Duration::from_secs(30),
    )
    .await
    .expect("TLS WebSocket connect");
    let event = tokio::time::timeout(Duration::from_secs(30), conn.next_event())
        .await
        .expect("no answer within 30s")
        .expect("socket error");
    // The docs say a failed login gets an `E` frame and a close.
    assert!(
        matches!(
            event,
            PushEvent::Ended(SessionEnd::PermanentError | SessionEnd::Closed)
        ),
        "{event:?}"
    );
}
