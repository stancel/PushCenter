// SPDX-License-Identifier: GPL-3.0-or-later
//! End-to-end engine tests against a mock HTTP API and a local WebSocket
//! server that speaks Pushover's frame protocol. No real Pushover calls.

use futures_util::{SinkExt, StreamExt};
use pushcenter_core::backoff::Backoff;
use pushcenter_core::engine::{EngineConfig, SharedStore};
use pushcenter_core::{ApiClient, Engine, EngineEvent, Session, StopReason, Store};
use serde_json::json;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::net::TcpListener;
use tokio::sync::mpsc;
use tokio_tungstenite::tungstenite::Message as Ws;
use url::Url;
use wiremock::matchers::{body_string_contains, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const SECRET: &str = "engine-test-secret";
const DEVICE: &str = "engineDevice1";

fn session() -> Session {
    Session {
        secret: SECRET.into(),
        device_id: DEVICE.into(),
        device_name: "engine-test".into(),
    }
}

fn msg(id: u64) -> serde_json::Value {
    json!({"id": id, "umid": id, "message": format!("m{id}"), "app": "test", "aid": 1, "date": id, "priority": 0})
}

fn messages(ids: &[u64]) -> ResponseTemplate {
    let list: Vec<_> = ids.iter().map(|i| msg(*i)).collect();
    ResponseTemplate::new(200).set_body_json(json!({"status":1,"messages":list}))
}

/// Commands for the fake push server's current connection.
enum Cmd {
    Send(&'static str),
}

/// Fake `wss://client.pushover.net/push`. Each accepted connection must log
/// in correctly; its login line is reported on `logins`, then it follows
/// commands from `cmds`.
async fn push_server() -> (
    String,
    mpsc::UnboundedSender<Cmd>,
    mpsc::UnboundedReceiver<String>,
) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("ws://{}", listener.local_addr().unwrap());
    let (cmd_tx, mut cmd_rx) = mpsc::unbounded_channel::<Cmd>();
    let (login_tx, login_rx) = mpsc::unbounded_channel();
    tokio::spawn(async move {
        while let Ok((tcp, _)) = listener.accept().await {
            let mut ws = tokio_tungstenite::accept_async(tcp).await.unwrap();
            let Some(Ok(Ws::Text(login))) = ws.next().await else {
                continue;
            };
            let _ = login_tx.send(login.to_string());
            // Pushover sends keep-alives as binary single bytes.
            ws.send(Ws::binary(b"#".to_vec())).await.unwrap();
            loop {
                tokio::select! {
                    cmd = cmd_rx.recv() => match cmd {
                        Some(Cmd::Send(s)) => {
                            if ws.send(Ws::binary(s.as_bytes().to_vec())).await.is_err() {
                                break;
                            }
                        }
                        None => return,
                    },
                    // Client closed or dropped: go accept the next connection.
                    incoming = ws.next() => match incoming {
                        Some(Ok(Ws::Close(_))) | Some(Err(_)) | None => break,
                        Some(Ok(_)) => {}
                    },
                }
            }
        }
    });
    (url, cmd_tx, login_rx)
}

async fn api_server() -> (MockServer, ApiClient) {
    let server = MockServer::start().await;
    let api = ApiClient::with_base(Url::parse(&format!("{}/1/", server.uri())).unwrap()).unwrap();
    Mock::given(method("POST"))
        .and(path(format!(
            "/1/devices/{DEVICE}/update_highest_message.json"
        )))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"status":1})))
        .mount(&server)
        .await;
    (server, api)
}

fn engine(
    api: ApiClient,
    push_url: String,
    keepalive: Duration,
) -> (
    Arc<Engine>,
    SharedStore,
    mpsc::UnboundedReceiver<EngineEvent>,
) {
    let store: SharedStore = Arc::new(Mutex::new(Store::open_in_memory().unwrap()));
    let (tx, rx) = mpsc::unbounded_channel();
    let config = EngineConfig {
        push_url,
        keepalive_timeout: keepalive,
        backoff: Backoff::new(Duration::from_millis(10), Duration::from_millis(50)),
        reload_delay: Duration::from_millis(10),
    };
    (
        Arc::new(Engine::new(api, store.clone(), session(), config, tx)),
        store,
        rx,
    )
}

async fn next(rx: &mut mpsc::UnboundedReceiver<EngineEvent>) -> EngineEvent {
    tokio::time::timeout(Duration::from_secs(5), rx.recv())
        .await
        .expect("timed out waiting for engine event")
        .expect("engine channel closed")
}

fn ids(e: &EngineEvent) -> Vec<u64> {
    match e {
        EngineEvent::CaughtUp(m) | EngineEvent::NewMessages(m) => m.iter().map(|m| m.id).collect(),
        other => panic!("expected messages, got {other:?}"),
    }
}

#[tokio::test]
async fn catch_up_listen_sync_and_permanent_error() {
    let (server, api) = api_server().await;
    // 1st download (catch-up): [10]. 2nd (after `!`): [10 again, 11] —
    // 10 is a duplicate the store must ignore. Then nothing.
    Mock::given(method("GET"))
        .and(path("/1/messages.json"))
        .respond_with(messages(&[10]))
        .up_to_n_times(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/1/messages.json"))
        .respond_with(messages(&[10, 11]))
        .up_to_n_times(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/1/messages.json"))
        .respond_with(messages(&[]))
        .mount(&server)
        .await;

    let (url, cmds, mut logins) = push_server().await;
    let (engine, store, mut events) = engine(api, url, Duration::from_secs(5));
    let run = tokio::spawn({
        let engine = engine.clone();
        async move { engine.run().await }
    });

    let caught = next(&mut events).await;
    assert!(matches!(caught, EngineEvent::CaughtUp(_)));
    assert_eq!(ids(&caught), [10]);
    assert_eq!(next(&mut events).await, EngineEvent::Connected);
    assert_eq!(
        logins.recv().await.unwrap(),
        format!("login:{DEVICE}:{SECRET}\n")
    );

    cmds.send(Cmd::Send("!")).unwrap();
    let new = next(&mut events).await;
    assert!(matches!(new, EngineEvent::NewMessages(_)));
    assert_eq!(ids(&new), [11]);

    cmds.send(Cmd::Send("E")).unwrap();
    let stop = tokio::time::timeout(Duration::from_secs(5), run)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(stop, StopReason::PermanentError);

    assert_eq!(store.lock().unwrap().unread_count().unwrap(), 2);

    // Each download was followed by a delete up to its highest id.
    let deletes: Vec<String> = server
        .received_requests()
        .await
        .unwrap()
        .into_iter()
        .filter(|r| r.url.path().ends_with("update_highest_message.json"))
        .map(|r| String::from_utf8(r.body).unwrap())
        .collect();
    assert_eq!(deletes.len(), 2);
    assert!(deletes[0].contains("message=10"));
    assert!(deletes[1].contains("message=11"));
}

#[tokio::test]
async fn reload_reconnects_and_resyncs_then_logged_in_elsewhere() {
    let (server, api) = api_server().await;
    Mock::given(method("GET"))
        .and(path("/1/messages.json"))
        .respond_with(messages(&[]))
        .up_to_n_times(1)
        .mount(&server)
        .await;
    // Arrived while reconnecting: picked up by the resync, reported as new.
    Mock::given(method("GET"))
        .and(path("/1/messages.json"))
        .respond_with(messages(&[20]))
        .up_to_n_times(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/1/messages.json"))
        .respond_with(messages(&[]))
        .mount(&server)
        .await;

    let (url, cmds, mut logins) = push_server().await;
    let (engine, _store, mut events) = engine(api, url, Duration::from_secs(5));
    let run = tokio::spawn(async move { engine.run().await });

    assert_eq!(next(&mut events).await, EngineEvent::Connected);
    logins.recv().await.unwrap();
    cmds.send(Cmd::Send("R")).unwrap();

    assert_eq!(next(&mut events).await, EngineEvent::Connected);
    logins.recv().await.unwrap();
    assert_eq!(ids(&next(&mut events).await), [20]);

    cmds.send(Cmd::Send("A")).unwrap();
    let stop = tokio::time::timeout(Duration::from_secs(5), run)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(stop, StopReason::LoggedInElsewhere);
}

#[tokio::test]
async fn silent_connection_times_out_and_reconnects() {
    let (server, api) = api_server().await;
    Mock::given(method("GET"))
        .and(path("/1/messages.json"))
        .respond_with(messages(&[]))
        .mount(&server)
        .await;

    let (url, cmds, mut logins) = push_server().await;
    let (engine, _store, mut events) = engine(api, url, Duration::from_millis(300));
    let run = tokio::spawn(async move { engine.run().await });

    assert_eq!(next(&mut events).await, EngineEvent::Connected);
    logins.recv().await.unwrap();
    // Server stays silent after its first keep-alive.
    match next(&mut events).await {
        EngineEvent::Disconnected { reason, .. } => {
            assert!(reason.contains("KeepAliveTimeout"), "{reason}")
        }
        other => panic!("expected Disconnected, got {other:?}"),
    }
    assert_eq!(next(&mut events).await, EngineEvent::Connected);
    logins.recv().await.unwrap();
    cmds.send(Cmd::Send("E")).unwrap();
    let stop = tokio::time::timeout(Duration::from_secs(5), run)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(stop, StopReason::PermanentError);
}

#[tokio::test]
async fn invalid_session_stops_before_connecting() {
    let (server, api) = api_server().await;
    Mock::given(method("GET"))
        .and(path("/1/messages.json"))
        .respond_with(
            ResponseTemplate::new(401)
                .set_body_json(json!({"status":0,"errors":["secret is invalid"]})),
        )
        .mount(&server)
        .await;
    let (engine, _store, _events) = engine(api, "ws://127.0.0.1:9".into(), Duration::from_secs(5));
    let stop = tokio::time::timeout(Duration::from_secs(5), engine.run())
        .await
        .unwrap();
    assert_eq!(stop, StopReason::SessionInvalid);
}

#[tokio::test]
async fn transient_failure_is_retried() {
    let (server, api) = api_server().await;
    Mock::given(method("GET"))
        .and(path("/1/messages.json"))
        .respond_with(ResponseTemplate::new(503))
        .up_to_n_times(2)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/1/messages.json"))
        .respond_with(messages(&[30]))
        .mount(&server)
        .await;
    let (url, cmds, _logins) = push_server().await;
    let (engine, _store, mut events) = engine(api, url, Duration::from_secs(5));
    let run = tokio::spawn(async move { engine.run().await });

    assert!(matches!(
        next(&mut events).await,
        EngineEvent::Disconnected { .. }
    ));
    assert!(matches!(
        next(&mut events).await,
        EngineEvent::Disconnected { .. }
    ));
    assert_eq!(ids(&next(&mut events).await), [30]);
    assert_eq!(next(&mut events).await, EngineEvent::Connected);
    cmds.send(Cmd::Send("E")).unwrap();
    tokio::time::timeout(Duration::from_secs(5), run)
        .await
        .unwrap()
        .unwrap();
}

#[tokio::test]
async fn acknowledge_emergency_message() {
    let (server, api) = api_server().await;
    Mock::given(method("GET")).and(path("/1/messages.json"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"status":1,"messages":[
            {"id":40,"umid":40,"message":"site down","app":"pager","aid":2,"date":1,"priority":2,"receipt":"rcptABC","acked":0}
        ]})))
        .mount(&server).await;
    Mock::given(method("POST"))
        .and(path("/1/receipts/rcptABC/acknowledge.json"))
        .and(body_string_contains(format!("secret={SECRET}")))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"status":1})))
        .expect(1)
        .mount(&server)
        .await;

    let (engine, store, _events) = engine(api, "ws://127.0.0.1:9".into(), Duration::from_secs(5));
    engine.sync().await.unwrap();
    assert_eq!(store.lock().unwrap().pending_acks().unwrap().len(), 1);
    engine.acknowledge(40).await.unwrap();
    assert!(store.lock().unwrap().pending_acks().unwrap().is_empty());
    assert!(engine.acknowledge(999).await.is_err());
}
