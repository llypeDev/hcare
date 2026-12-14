use super::*;
use crate::whatsapp::valid_setting;
use axum::{Json, Router, extract::Query, http::HeaderMap, routing::get};
use serde_json::json;
use std::collections::HashMap;

#[test]
fn config_formats_match_sender_requirements() {
    for (name, good, bad) in [
        ("WHATSAPP_GRAPH_VERSION", "v27.0", "v27"),
        ("WHATSAPP_PHONE_NUMBER_ID", "1234", "+5511"),
        ("WHATSAPP_BUSINESS_ACCOUNT_ID", "1234", "123/45"),
        ("WHATSAPP_APP_ID", "1234", "1234 "),
        ("WHATSAPP_ALERT_PHONE", "+55 (11) 99999-0000", "11999990000"),
        ("WHATSAPP_ACCESS_TOKEN", "abc123", "abc\n123"),
        ("WHATSAPP_ALERT_TEMPLATE", "alerta_ponto", "Alerta de ponto"),
        ("WHATSAPP_PROVIDER", "wppconnect", "baileys"),
        ("WPPCONNECT_URL", "http://wppconnect:21465", "wppconnect:21465"),
        ("WPPCONNECT_SESSION", "homecare", "home/care"),
        ("WPPCONNECT_SECRET_KEY", "k3y-Segura_1", "THISISMYSECURETOKEN"),
        ("WPPCONNECT_WEBHOOK_TOKEN", "abcdefghijklmnopqrstuvwx", "curto"),
    ] {
        assert!(valid_setting(name, good));
        assert!(!valid_setting(name, bad));
        assert!(!valid_setting(name, ""));
    }
}

fn alert_model() -> Value {
    let mut model: Value = serde_json::from_str(include_str!(
        "../../../../../../docs/whatsapp/alerta_ponto.json"
    ))
    .unwrap();
    model["status"] = json!("APPROVED");
    model
}

#[test]
fn alert_model_needs_approval_and_correct_parameters() {
    assert!(check_template(&alert_model()).is_ok());
    let mut model = alert_model();
    model["status"] = json!("PAUSED");
    assert!(check_template(&model).is_err());
    for text in [
        "{{1}} {{2}}",
        "{{3}} {{2}} {{1}}",
        "{{1}} {{2}} {{3}} {{4}}",
    ] {
        let mut model = alert_model();
        model["components"][0]["text"] = json!(text);
        assert!(check_template(&model).is_err());
    }
    let mut other: Value = serde_json::from_str(include_str!(
        "../../../../../../docs/whatsapp/confirmacao_plantao.json"
    ))
    .unwrap();
    other["status"] = json!("APPROVED");
    assert!(check_template(&other).is_err());
}

#[tokio::test]
async fn read_only_graph_checks_account_and_never_follows_next_url() {
    let routes = Router::new()
        .route("/phone_numbers", get(|headers: HeaderMap, Query(q): Query<HashMap<String,String>>| async move {
            assert_eq!(headers["authorization"], "Bearer dummy");
            assert!(!q.contains_key("access_token"));
            if q.get("after").map(String::as_str) != Some("second") {
                return Json(json!({"data":[],"paging":{"cursors":{"after":"second"},"next":"https://invalid.invalid"}}));
            }
            Json(json!({"data":[
                {"id":"1","status":"CONNECTED","display_phone_number":"+55 11 99999-0000"},
                {"id":"2","status":"PENDING","display_phone_number":"+55 11 99999-0001"}
            ]}))
        }))
        .route("/subscribed_apps", get(|| async {
            Json(json!({"data":[{"whatsapp_business_api_data":{"id":"100"}}]}))
        }))
        .route("/message_templates", get(|| async {
            let mut wrong_locale = alert_model();
            wrong_locale["name"] = json!("other");
            wrong_locale["language"] = json!("en_US");
            Json(json!({"data":[wrong_locale,alert_model()]}))
        }))
        .route("/denied",get(|| async {(axum::http::StatusCode::FORBIDDEN,"sensitive response")}));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let api = Graph {
        client: client().unwrap(),
        base: format!("http://{}", listener.local_addr().unwrap()),
        token: "dummy".into(),
    };
    let server = tokio::spawn(async move { axum::serve(listener, routes).await.unwrap() });
    api.sender("1", "5511999991111").await.unwrap();
    assert!(api.sender("1", "5511999990000").await.is_err());
    assert!(api.sender("2", "5511999991111").await.is_err());
    assert!(api.sender("3", "5511999991111").await.is_err());
    api.subscription("100").await.unwrap();
    assert!(api.subscription("101").await.is_err());
    api.template("alerta_ponto").await.unwrap();
    assert!(api.template("other").await.is_err());
    let error = api.find("denied", &[], |_| true).await.unwrap_err();
    assert!(!error.contains("sensitive"));
    server.abort();
}
