// SPDX-License-Identifier: GPL-3.0-or-later
//! HTTP API client against a local mock server. No real Pushover calls.

use pushcenter_core::{ApiClient, Error, LoginOutcome, Session};
use serde_json::json;
use url::Url;
use wiremock::matchers::{body_string_contains, header_regex, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

const SECRET: &str = "test-secret-DO-NOT-LEAK-1234567890";

async fn setup() -> (MockServer, ApiClient) {
    let server = MockServer::start().await;
    let base = Url::parse(&format!("{}/1/", server.uri())).unwrap();
    (server, ApiClient::with_base(base).unwrap())
}

fn session() -> Session {
    Session {
        secret: SECRET.into(),
        device_id: "dev123ABC".into(),
        device_name: "pushcenter-test".into(),
    }
}

#[tokio::test]
async fn login_success_sends_form_and_user_agent() {
    let (server, api) = setup().await;
    Mock::given(method("POST"))
        .and(path("/1/users/login.json"))
        .and(body_string_contains("email=me%40example.com"))
        .and(body_string_contains("password=hunter2"))
        .and(header_regex(
            "user-agent",
            "^PushCenter/.*unofficial Pushover Open Client",
        ))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(json!({"status":1,"request":"r","id":"userkey","secret":SECRET})),
        )
        .expect(1)
        .mount(&server)
        .await;
    let out = api.login("me@example.com", "hunter2", None).await.unwrap();
    assert_eq!(
        out,
        LoginOutcome::LoggedIn {
            secret: SECRET.into()
        }
    );
}

#[tokio::test]
async fn login_two_factor_flow() {
    let (server, api) = setup().await;
    Mock::given(method("POST"))
        .and(path("/1/users/login.json"))
        .and(body_string_contains("twofa=123456"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({"status":1,"id":"u","secret":SECRET})),
        )
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/1/users/login.json"))
        .respond_with(ResponseTemplate::new(412).set_body_json(
            json!({"status":0,"errors":["two-factor authentication code required"]}),
        ))
        .mount(&server)
        .await;
    assert_eq!(
        api.login("me@example.com", "pw", None).await.unwrap(),
        LoginOutcome::TwoFactorRequired
    );
    assert_eq!(
        api.login("me@example.com", "pw", Some("123456"))
            .await
            .unwrap(),
        LoginOutcome::LoggedIn {
            secret: SECRET.into()
        }
    );
}

#[tokio::test]
async fn login_bad_password_is_api_error() {
    let (server, api) = setup().await;
    Mock::given(method("POST"))
        .and(path("/1/users/login.json"))
        .respond_with(
            ResponseTemplate::new(400)
                .set_body_json(json!({"status":0,"errors":["invalid email and/or password"]})),
        )
        .mount(&server)
        .await;
    let err = api
        .login("me@example.com", "wrong", None)
        .await
        .unwrap_err();
    match &err {
        Error::Api {
            http_status,
            errors,
        } => {
            assert_eq!(*http_status, 400);
            assert_eq!(errors, &vec!["invalid email and/or password".to_string()]);
        }
        other => panic!("unexpected {other:?}"),
    }
    assert!(!err.to_string().contains("wrong"));
}

#[tokio::test]
async fn register_device_and_name_taken() {
    let (server, api) = setup().await;
    Mock::given(method("POST"))
        .and(path("/1/devices.json"))
        .and(body_string_contains("name=taken"))
        .respond_with(
            ResponseTemplate::new(400)
                .set_body_json(json!({"status":0,"errors":{"name":["has already been taken"]}})),
        )
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/1/devices.json"))
        .and(body_string_contains("os=O"))
        .and(body_string_contains("name=pushcenter-desk"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({"status":1,"id":"newDevice42"})),
        )
        .mount(&server)
        .await;
    assert_eq!(
        api.register_device(SECRET, "pushcenter-desk")
            .await
            .unwrap(),
        "newDevice42"
    );
    let err = api.register_device(SECRET, "taken").await.unwrap_err();
    assert!(
        err.to_string().contains("name has already been taken"),
        "{err}"
    );
}

#[tokio::test]
async fn invalid_device_name_never_sent() {
    let (server, api) = setup().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(500))
        .expect(0)
        .mount(&server)
        .await;
    let err = api.register_device(SECRET, "bad name!").await.unwrap_err();
    assert!(matches!(err, Error::InvalidInput(_)));
}

#[tokio::test]
async fn download_sorts_and_delete_posts_highest() {
    let (server, api) = setup().await;
    Mock::given(method("GET"))
        .and(path("/1/messages.json"))
        .and(query_param("secret", SECRET))
        .and(query_param("device_id", "dev123ABC"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "status":1,
            "messages":[
                {"id":380698969174458372u64,"umid":5,"message":"second","app":"A","aid":1,"date":20,"priority":0},
                {"id":380698801670733826u64,"umid":4,"message":"first","app":"A","aid":1,"date":10,"priority":0,"title":"Hi"}
            ]})))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/1/devices/dev123ABC/update_highest_message.json"))
        .and(body_string_contains("message=380698969174458372"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"status":1})))
        .expect(1)
        .mount(&server)
        .await;

    let msgs = api.download_messages(&session()).await.unwrap();
    assert_eq!(msgs.len(), 2);
    assert_eq!(msgs[0].message, "first");
    assert_eq!(msgs[0].display_title(), "Hi");
    assert_eq!(msgs[1].display_title(), "A");
    api.delete_through(&session(), msgs[1].id).await.unwrap();
}

#[tokio::test]
async fn acknowledge_receipt() {
    let (server, api) = setup().await;
    Mock::given(method("POST"))
        .and(path("/1/receipts/rcpt789/acknowledge.json"))
        .and(body_string_contains("secret="))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"status":1})))
        .expect(1)
        .mount(&server)
        .await;
    api.acknowledge(SECRET, "rcpt789").await.unwrap();
    assert!(matches!(
        api.acknowledge(SECRET, "../../evil").await,
        Err(Error::InvalidInput(_))
    ));
}

#[tokio::test]
async fn icon_url_is_beside_api_version() {
    let (server, api) = setup().await;
    Mock::given(method("GET"))
        .and(path("/icons/HopmnR5uQ4cmXen.png"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(b"\x89PNG".to_vec()))
        .mount(&server)
        .await;
    assert_eq!(
        &api.fetch_icon("HopmnR5uQ4cmXen").await.unwrap()[..],
        b"\x89PNG"
    );
}

#[tokio::test]
async fn unauthorized_is_session_invalid() {
    let (server, api) = setup().await;
    Mock::given(method("GET"))
        .and(path("/1/messages.json"))
        .respond_with(
            ResponseTemplate::new(400)
                .set_body_json(json!({"status":0,"errors":["secret is invalid"]})),
        )
        .mount(&server)
        .await;
    assert!(matches!(
        api.download_messages(&session()).await,
        Err(Error::SessionInvalid)
    ));
}

#[tokio::test]
async fn errors_never_contain_the_secret() {
    // Non-JSON server error.
    let (server, api) = setup().await;
    Mock::given(method("GET"))
        .and(path("/1/messages.json"))
        .respond_with(ResponseTemplate::new(502).set_body_string("bad gateway"))
        .mount(&server)
        .await;
    let err = api.download_messages(&session()).await.unwrap_err();
    assert!(err.is_transient());
    assert!(!format!("{err} {err:?}").contains(SECRET));

    // Connection refused: reqwest errors normally include the URL, which
    // has the secret in its query string.
    let dead = ApiClient::with_base(Url::parse("http://127.0.0.1:9/1/").unwrap()).unwrap();
    let err = dead.download_messages(&session()).await.unwrap_err();
    assert!(matches!(err, Error::Http(_)));
    assert!(!format!("{err} {err:?}").contains(SECRET), "{err:?}");
}
