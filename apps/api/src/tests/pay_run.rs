use super::*;

#[sqlx::test]
async fn payroll_cycle(pool: PgPool) {
    auth::test_user(&pool, "coord", "coordenacao", "senha-de-teste-1").await;
    auth::test_user(&pool, "dp", "dp", "senha-de-teste-2").await;
    let coord = session(&sign_in(&pool, "coord", "senha-de-teste-1").await);
    let dp = session(&sign_in(&pool, "dp", "senha-de-teste-2").await);
    sqlx::raw_sql("INSERT INTO professionals(name) VALUES ('Ana'),('Bia');
        INSERT INTO locations(name) VALUES ('Casa');
        INSERT INTO shifts(professional_id,location_id,professional,location,starts_at,ends_at)
        VALUES (1,1,'Ana','Casa','2026-01-31 19:00-03','2026-02-01 07:00-03');
        INSERT INTO work_periods(shift_id,professional_id,recorded_by,entered_at,paused_at,resumed_at,exited_at)
        VALUES(1,1,1,'2026-01-31 19:00-03','2026-01-31 23:30-03','2026-02-01 00:30-03','2026-02-01 07:00-03')")
        .execute(&pool).await.unwrap();
    let path = "/api/folha/2026-01";
    let get = || call(&pool, "GET", path, &dp, None);
    let post = |v| call(&pool, "POST", path, &coord, Some(v));
    let sheet = body(get().await).await;
    let row = &sheet["rows"][0];
    assert_eq!(row["worked"], 16200);
    let terms = json!({"contract":"clt","basis":"hora","rate":2500,"units":0,"registration":"001","dependents":0,
        "changes":[{"kind":"provento","label":"Adicional","amount":750},{"kind":"desconto","label":"Vale","amount":200},{"kind":"encargo","label":"Empresa","amount":1000}],"manual":null,"note":""});
    let save = json!({"action":"save","person":1,"terms":terms,"source":row["source"],"review":true,"revision":0});
    assert_eq!(
        call(&pool, "POST", path, &dp, Some(save.clone()))
            .await
            .status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(post(save.clone()).await.status(), StatusCode::NO_CONTENT);
    assert_eq!(post(save.clone()).await.status(), StatusCode::CONFLICT);
    let current = body(get().await).await;
    let a = &current["rows"][0]["amounts"];
    assert_eq!(a["base"], 11250);
    assert_eq!(a["net"], 10900);
    assert_eq!(a["employer"], 1960);
    sqlx::query("UPDATE work_periods SET entered_at='2026-01-31 18:00-03'")
        .execute(&pool)
        .await
        .unwrap();
    let close = json!({"action":"close","revision":1,"company":"Empresa","document":"12345678000199","approval":"Conferido"});
    assert_eq!(
        post(close.clone()).await.status(),
        StatusCode::UNPROCESSABLE_ENTITY
    );
    sqlx::query("UPDATE work_periods SET entered_at='2026-01-31 19:00-03'")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(post(close).await.status(), StatusCode::NO_CONTENT);
    sqlx::query("UPDATE professionals SET name='Outro' WHERE id=1")
        .execute(&pool)
        .await
        .unwrap();
    let closed = body(get().await).await;
    assert_eq!(closed["rows"][0]["name"], "Ana");
    assert_eq!(closed["closed"], true);
    let mut invalid = save.clone();
    invalid["revision"] = json!(2);
    assert_eq!(post(invalid).await.status(), StatusCode::CONFLICT);
    let pay = json!({"action":"pay","revision":2,"day":"2026-02-01","person":1,"cents":10000,"reference":"PIX 1"});
    let (a, b) = tokio::join!(post(pay.clone()), post(pay.clone()));
    assert!(matches!(
        (a.status().as_u16(), b.status().as_u16()),
        (204, 409) | (409, 204)
    ));
    let mut over = pay;
    over["revision"] = json!(3);
    assert_eq!(post(over).await.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let mut reopen = json!({"action":"reopen","revision":3,"reason":"Retificar"});
    assert_eq!(
        post(reopen.clone()).await.status(),
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(
        post(json!({"action":"reverse","revision":3,"id":3,"reason":"Erro de registro"}))
            .await
            .status(),
        StatusCode::NO_CONTENT
    );
    reopen["revision"] = json!(4);
    assert_eq!(post(reopen).await.status(), StatusCode::NO_CONTENT);
    let open = body(get().await).await;
    assert_eq!(open["rows"][0]["reviewed"], false);
    assert_eq!(open["events"].as_array().unwrap().len(), 5);
    let mut pj = terms;
    pj["contract"] = json!("pj");
    pj["basis"] = json!("plantao");
    pj["units"] = json!(2);
    let mut item =
        json!({"action":"save","revision":5,"person":2,"terms":pj,"source":"","review":false});
    assert_eq!(
        post(item.clone()).await.status(),
        StatusCode::UNPROCESSABLE_ENTITY
    );
    item["terms"]["manual"] = json!({"inss":0,"irrf":0,"fgts":0});
    assert_eq!(post(item).await.status(), StatusCode::NO_CONTENT);
    assert_eq!(body(get().await).await["rows"][0]["amounts"]["base"], 5000);
}
