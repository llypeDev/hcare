use super::*;

async fn setup(pool: &PgPool) -> String {
    auth::test_user(pool, "coord", "coordenacao", "senha-de-teste-1").await;
    sqlx::query("INSERT INTO locations(name) VALUES ('Centro')")
        .execute(pool)
        .await
        .unwrap();
    session(&sign_in(pool, "coord", "senha-de-teste-1").await)
}

#[sqlx::test]
async fn coordination_only(pool: PgPool) {
    setup(&pool).await;
    auth::test_user(&pool, "dp", "dp", "senha-de-teste-2").await;
    sqlx::raw_sql(
        "INSERT INTO professionals(name) VALUES ('Ana');
        INSERT INTO users(login,name,role,password_hash,professional_id)
        SELECT 'ana','Ana','profissional',password_hash,1 FROM users WHERE login='dp';",
    )
    .execute(&pool)
    .await
    .unwrap();
    for login in ["dp", "ana"] {
        let cookie = session(&sign_in(&pool, login, "senha-de-teste-2").await);
        for (method, path) in [
            ("GET", "/api/billing?month=2026-01"),
            ("POST", "/api/billing"),
            ("POST", "/api/billing/1/close"),
            ("GET", "/api/billing/1/integration"),
            ("PUT", "/api/billing/1/invoice"),
            ("POST", "/api/billing/1/invoice/issue"),
            ("POST", "/api/billing/1/bank"),
            ("POST", "/api/billing/1/refresh"),
            ("GET", "/api/stock"),
            ("POST", "/api/stock"),
            ("GET", "/api/stock/1/movements"),
            ("POST", "/api/stock/1/movements"),
        ] {
            assert_eq!(
                call(&pool, method, path, &cookie, None).await.status(),
                StatusCode::FORBIDDEN
            );
        }
    }
}

#[sqlx::test]
async fn test_ledger_and_invoice_draft(pool: PgPool) {
    let coord = setup(&pool).await;
    let create = json!({"request_id":"0123456789abcdef0123456789abcdef","sandbox":true,
        "payer":"Empresa","description":"Plantões","cents":12345,"due_on":"2026-09-30"});
    assert_eq!(
        call(&pool, "POST", "/api/billing", &coord, Some(create))
            .await
            .status(),
        StatusCode::CREATED
    );
    assert_eq!(
        body(call(&pool, "GET", "/api/billing?month=2026-09", &coord, None).await).await,
        json!([])
    );
    let save = |rev| {
        call(
            &pool,
            "PUT",
            "/api/billing/1/invoice",
            &coord,
            Some(json!({"revision":rev,
        "customer":"","service_code":"TEST","service_name":"Serviço","description":"Serviço de teste",
        "notes":"Teste","effective_date":"2026-09-30"})),
        )
    };
    assert_eq!(save(0).await.status(), StatusCode::NO_CONTENT);
    assert_eq!(save(0).await.status(), StatusCode::CONFLICT);
    assert_eq!(save(1).await.status(), StatusCode::NO_CONTENT);
    let info = body(call(&pool, "GET", "/api/billing/1/integration", &coord, None).await).await;
    assert_eq!(info["document"]["revision"], 2);
    let listed = body(
        call(
            &pool,
            "GET",
            "/api/billing?month=2026-09&sandbox=true",
            &coord,
            None,
        )
        .await,
    )
    .await;
    assert_eq!(listed[0]["invoice_state"], "draft");
    sqlx::query("UPDATE service_invoices SET state='sending'")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(save(2).await.status(), StatusCode::CONFLICT);
    let cancel = Some(json!({"action":"cancel","reason":"Duplicado"}));
    assert_eq!(
        call(&pool, "POST", "/api/billing/1/close", &coord, cancel)
            .await
            .status(),
        StatusCode::CONFLICT
    );
}

#[sqlx::test]
async fn charge_lifecycle(pool: PgPool) {
    let coord = setup(&pool).await;
    let input = json!({"payer":"Pagador","description":"Plantões","cents":12345,
        "location_id":1,"due_on":"2024-02-29","request_id":"0123456789abcdef0123456789abcdef"});
    let create = |v| call(&pool, "POST", "/api/billing", &coord, Some(v));
    let list = || call(&pool, "GET", "/api/billing?month=2024-02", &coord, None);
    for (field, bad) in [
        ("payer", json!("  ")),
        ("cents", json!(-1)),
        ("due_on", json!("2024-02-30")),
        ("request_id", json!("")),
    ] {
        let mut value = input.clone();
        value[field] = bad;
        assert_eq!(
            create(value).await.status(),
            StatusCode::UNPROCESSABLE_ENTITY
        );
    }
    assert_eq!(create(input.clone()).await.status(), StatusCode::CREATED);
    assert_eq!(create(input.clone()).await.status(), StatusCode::CONFLICT);
    let data = body(list().await).await;
    assert_eq!(data.as_array().unwrap().len(), 1);
    assert_eq!(data[0]["state"], "overdue");
    assert_eq!(data[0]["location"], "Centro");
    assert_eq!(data[0]["cents"], 12345);
    assert_eq!(
        body(call(&pool, "GET", "/api/billing?month=2024-03", &coord, None).await).await,
        json!([])
    );
    let close = |v| call(&pool, "POST", "/api/billing/1/close", &coord, Some(v));
    assert_eq!(
        close(json!({"action":"receive","received_on":"2099-01-01"}))
            .await
            .status(),
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(
        close(json!({"action":"cancel","reason":" "}))
            .await
            .status(),
        StatusCode::UNPROCESSABLE_ENTITY
    );
    let receive = || close(json!({"action":"receive","received_on":"2024-03-02"}));
    let (a, b) = tokio::join!(receive(), receive());
    let mut results = [a.status(), b.status()];
    results.sort();
    assert_eq!(results, [StatusCode::NO_CONTENT, StatusCode::CONFLICT]);
    let cancel = json!({"action":"cancel","reason":"Duplicidade"});
    assert_eq!(close(cancel.clone()).await.status(), StatusCode::CONFLICT);
    let paid = body(list().await).await;
    assert_eq!(paid[0]["state"], "paid");
    assert_eq!(paid[0]["received_on"], "2024-03-02");
    assert_eq!(paid[0]["closed_by"], "coord");
    let mut other = input;
    other["request_id"] = json!("0123456789abcdef0123456789abcdee");
    assert_eq!(create(other).await.status(), StatusCode::CREATED);
    let second = body(list().await).await;
    let path = format!("/api/billing/{}/close", second[0]["id"]);
    assert_eq!(
        call(&pool, "POST", &path, &coord, Some(cancel))
            .await
            .status(),
        StatusCode::NO_CONTENT
    );
    let after = body(list().await).await;
    assert_eq!(after[1]["state"], "cancelled");
    assert_eq!(after[1]["cancellation"], "Duplicidade");
}

#[sqlx::test]
async fn stock_ledger(pool: PgPool) {
    let coord = setup(&pool).await;
    let create = |name| {
        call(
            &pool,
            "POST",
            "/api/stock",
            &coord,
            Some(json!({
        "name":name,"minimum":4,"initial":8,"unit":"cx"})),
        )
    };
    assert_eq!(create("Luvas").await.status(), StatusCode::CREATED);
    assert_eq!(create(" luvas ").await.status(), StatusCode::CONFLICT);
    let path = "/api/stock/1/movements";
    let adjust = |revision, quantity, direction, location_id| {
        call(
            &pool,
            "POST",
            path,
            &coord,
            Some(json!({
        "revision":revision,"quantity":quantity,"direction":direction,"location_id":location_id,"reason":"Entrega"})),
        )
    };
    assert_eq!(adjust(1, 9, "out", 1).await.status(), StatusCode::CONFLICT);
    assert_eq!(
        adjust(1, 0, "in", 1).await.status(),
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(
        adjust(1, 3, "out", 999).await.status(),
        StatusCode::UNPROCESSABLE_ENTITY
    );
    let (a, b) = tokio::join!(adjust(1, 4, "out", 1), adjust(1, 4, "out", 1));
    let mut results = [a.status(), b.status()];
    results.sort();
    assert_eq!(results, [StatusCode::NO_CONTENT, StatusCode::CONFLICT]);
    assert_eq!(adjust(2, 3, "in", 1).await.status(), StatusCode::NO_CONTENT);
    let items = body(call(&pool, "GET", "/api/stock", &coord, None).await).await;
    assert_eq!(items[0]["balance"], 7);
    assert_eq!(items[0]["revision"], 3);
    let data = body(call(&pool, "GET", path, &coord, None).await).await;
    assert_eq!(data.as_array().unwrap().len(), 3);
    assert_eq!(data[0]["recorded_by"], "coord");
    assert_eq!(data[1]["location"], "Centro");
    assert_eq!(data[1]["delta"], -4);
    assert_eq!(data[1]["balance"], 4);
    assert_eq!(data[2]["reason"], "Saldo inicial");
}
