use super::*;
use axum::{
    Router,
    routing::{get, post},
};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

fn provider() -> Provider {
    Provider {
        http: reqwest::Client::new(),
        base: String::new(),
        key: "mock".into(),
        sandbox: true,
        token: "mock-notify".into(),
        taxes: Some(json!({"iss":1,"retainIss":false,"ir":0,"pis":0,"cofins":0,"csll":0,"inss":0})),
    }
}
async fn origin(router: Router) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    url
}
async fn seed(pool: &PgPool) {
    sqlx::raw_sql("INSERT INTO users(name,login,role,password_hash) VALUES ('Admin','admin','coordenacao','test');
        INSERT INTO charges(request_id,payer,description,due_on,cents,created_by,sandbox)
        VALUES ('demo','Teste','Serviço','2025-12-10',15471,1,true),
               ('live','Real','Serviço','2025-12-10',15471,1,false);")
        .execute(pool).await.unwrap();
}

#[test]
fn exact_amounts_and_configuration() {
    for (value, expected) in [
        (json!(154.71), Some(15471)),
        (json!(0.1), Some(10)),
        (json!(10), Some(1000)),
        (json!(0.001), None),
        (json!(-1), None),
        (json!("100"), None),
    ] {
        assert_eq!(cents(&value), expected)
    }
    assert!(!identifier("pay_x?fields=abc", "pay_"));
    assert!(parse_taxes("{}").is_none());
    assert!(parse_taxes(&provider().taxes.unwrap().to_string()).is_some());
}
fn payment(state: &str) -> Value {
    json!({"id":"pay_test","customer":"cus_test","externalReference":"hc-demo","value":154.71,
        "dueDate":"2025-12-10","billingType":"PIX","paymentDate":"2025-12-11","status":state})
}
fn link() -> Audit<'static> {
    Audit {
        source: "link",
        actor: Some(1),
        event_id: None,
    }
}
fn refresh_audit() -> Audit<'static> {
    Audit {
        source: "refresh",
        actor: Some(1),
        event_id: None,
    }
}

#[sqlx::test]
async fn settlement_uses_trusted_provider_data(pool: PgPool) {
    seed(&pool).await;
    let mut api = provider();
    let reads = Arc::new(AtomicUsize::new(0));
    let hits = reads.clone();
    api.base = origin(Router::new().route(
        "/payments/pay_test",
        get(move |h: HeaderMap| async move {
            assert_eq!(h["access_token"], "mock");
            hits.fetch_add(1, Ordering::SeqCst);
            Json(payment("RECEIVED"))
        }),
    ))
    .await;
    let mut wrong = payment("RECEIVED");
    wrong["value"] = json!(154.72);
    assert!(bank::apply(&pool, &api, 1, &wrong, link()).await.is_err());
    assert!(
        bank::apply(&pool, &api, 2, &payment("RECEIVED"), link())
            .await
            .is_err()
    );
    bank::apply(&pool, &api, 1, &payment("CONFIRMED"), link())
        .await
        .unwrap();
    let result = || {
        sqlx::query_as::<_, (String, bool)>(
            "SELECT bank_status,closed_at IS NOT NULL FROM charges WHERE id=1",
        )
        .fetch_one(&pool)
    };
    assert_eq!(result().await.unwrap(), ("pending".into(), false));
    bank::apply(&pool, &api, 1, &wrong, refresh_audit())
        .await
        .unwrap();
    assert_eq!(result().await.unwrap(), ("review".into(), false));
    let msg =
        br#"{"id":"event1","event":"PAYMENT_RECEIVED","payment":{"id":"pay_test","value":1}}"#;
    let mut headers = HeaderMap::new();
    headers.insert("asaas-access-token", "other".parse().unwrap());
    assert_eq!(
        process_webhook(&pool, &api, &headers, msg)
            .await
            .unwrap_err()
            .0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(reads.load(Ordering::SeqCst), 0);
    headers.insert("asaas-access-token", "mock-notify".parse().unwrap());
    for _ in 0..2 {
        assert_eq!(
            process_webhook(&pool, &api, &headers, msg).await.unwrap(),
            StatusCode::OK
        )
    }
    assert_eq!(result().await.unwrap(), ("settled".into(), true));
    assert_eq!(reads.load(Ordering::SeqCst), 1);
    let settled:bool=sqlx::query_scalar("SELECT bank_settled AND received_on='2025-12-11' AND closed_by IS NULL FROM charges WHERE id=1").fetch_one(&pool).await.unwrap();
    assert!(settled);
    bank::apply(&pool, &api, 1, &payment("REFUNDED"), refresh_audit())
        .await
        .unwrap();
    assert_eq!(result().await.unwrap(), ("review".into(), true));
}

async fn draft(pool: &PgPool) {
    sqlx::query("INSERT INTO service_invoices(charge_id,sandbox,customer,service_code,service_name,description,notes,effective_date,updated_by)
        VALUES(1,true,'cus_test','99.99.99','Teste','Serviço','Simulado','2025-12-10',1)").execute(pool).await.unwrap();
}
fn input() -> invoice::Issue {
    serde_json::from_value(
        json!({"revision":1,"confirmed":true,"sandbox":true,"taxes":provider().taxes}),
    )
    .unwrap()
}
fn invoice(status: &str) -> Value {
    json!({"id":"inv_test","status":status,"value":154.71,"externalReference":"hc-nf-demo","customer":"cus_test","number":"42"})
}

#[sqlx::test]
async fn issue_once_then_wait_for_authorization(pool: PgPool) {
    seed(&pool).await;
    draft(&pool).await;
    let mut api = provider();
    let calls = Arc::new(AtomicUsize::new(0));
    let hits = calls.clone();
    api.base = origin(
        Router::new()
            .route(
                "/invoices",
                post(move |Json(body): Json<Value>| async move {
                    assert_eq!(body["value"], 154.71);
                    assert_eq!(body["updatePayment"], false);
                    assert_eq!(body["externalReference"], "hc-nf-demo");
                    assert_eq!(body["customer"], "cus_test");
                    hits.fetch_add(1, Ordering::SeqCst);
                    Json(invoice("SCHEDULED"))
                }),
            )
            .route(
                "/invoices/inv_test",
                get(|| async { Json(invoice("AUTHORIZED")) }),
            ),
    )
    .await;
    let issue = || invoice::submit(&pool, &api, 1, 1, input());
    let (a, b) = tokio::join!(issue(), issue());
    assert_ne!(a.is_ok(), b.is_ok());
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    let state = || {
        sqlx::query_scalar::<_, String>("SELECT state FROM service_invoices WHERE charge_id=1")
            .fetch_one(&pool)
    };
    assert_eq!(state().await.unwrap(), "scheduled");
    let msg = br#"{"id":"nf1","event":"INVOICE_AUTHORIZED","invoice":{"id":"inv_test"}}"#;
    let mut headers = HeaderMap::new();
    headers.insert("asaas-access-token", "mock-notify".parse().unwrap());
    process_webhook(&pool, &api, &headers, msg).await.unwrap();
    invoice::apply(&pool, &api, 1, &invoice("SCHEDULED"), refresh_audit())
        .await
        .unwrap();
    assert_eq!(state().await.unwrap(), "authorized");
    assert!(
        !sqlx::query_scalar::<_, bool>("SELECT closed_at IS NOT NULL FROM charges WHERE id=1")
            .fetch_one(&pool)
            .await
            .unwrap()
    );
}

#[sqlx::test]
async fn uncertain_invoice_requires_reconciliation(pool: PgPool) {
    seed(&pool).await;
    draft(&pool).await;
    let mut api = provider();
    api.base =
        origin(Router::new().route("/invoices", post(|| async { StatusCode::GATEWAY_TIMEOUT })))
            .await;
    for _ in 0..2 {
        assert!(invoice::submit(&pool, &api, 1, 1, input()).await.is_err());
    }
    assert_eq!(
        sqlx::query_scalar::<_, String>("SELECT state FROM service_invoices")
            .fetch_one(&pool)
            .await
            .unwrap(),
        "unknown"
    );
    let mut other = invoice("AUTHORIZED");
    other["externalReference"] = json!("hc-nf-outra");
    assert!(
        invoice::apply(&pool, &api, 1, &other, refresh_audit())
            .await
            .is_err()
    );
    invoice::apply(&pool, &api, 1, &invoice("AUTHORIZED"), refresh_audit())
        .await
        .unwrap();
}
