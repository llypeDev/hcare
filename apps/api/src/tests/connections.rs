use super::*;

#[sqlx::test]
async fn central(pool: PgPool) {
    auth::test_user(&pool, "coord", "coordenacao", "senha-de-teste-1").await;
    auth::test_user(&pool, "dp", "dp", "senha-de-teste-2").await;
    let coord = session(&sign_in(&pool, "coord", "senha-de-teste-1").await);
    let dp = session(&sign_in(&pool, "dp", "senha-de-teste-2").await);
    let hub = "/api/integrations";
    let list = || call(&pool, "GET", hub, &coord, None);
    assert_eq!(
        call(&pool, "GET", hub, &dp, None).await.status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        call(&pool, "GET", hub, "", None).await.status(),
        StatusCode::UNAUTHORIZED
    );
    let unlock = "/api/integrations/unlock";
    let key = json!({"key":"32".repeat(32),"create":true});
    assert_eq!(
        call(&pool, "POST", unlock, &dp, Some(key.clone()))
            .await
            .status(),
        StatusCode::FORBIDDEN
    );
    let initial = body(list().await).await;
    assert_eq!(initial["items"].as_array().unwrap().len(), 4);
    if initial["managed_key"] == false {
        assert_eq!(initial["vault"], "new");
        assert_eq!(
            call(&pool, "POST", unlock, &coord, Some(key))
                .await
                .status(),
            StatusCode::NO_CONTENT
        );
        assert_eq!(
            call(
                &pool,
                "POST",
                unlock,
                &coord,
                Some(json!({"key":"34".repeat(32),"create":false}))
            )
            .await
            .status(),
            StatusCode::LOCKED
        );
    }
    let path = "/api/integrations/whatsapp";
    let put = |v| call(&pool, "PUT", path, &coord, Some(v));
    let payload = json!({"action":"save","revision":0,"fields":{
        "WHATSAPP_PROVIDER":"meta","WHATSAPP_PHONE_NUMBER_ID":"10101","WHATSAPP_APP_SECRET":"sensitive-app-secret",
        "WHATSAPP_ACCESS_TOKEN":"sensitive-token","WHATSAPP_VERIFY_TOKEN":"sensitive-hook"
    }});
    assert_eq!(
        call(&pool, "PUT", path, &dp, Some(payload.clone()))
            .await
            .status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(put(payload.clone()).await.status(), StatusCode::NO_CONTENT);
    assert_eq!(put(payload).await.status(), StatusCode::CONFLICT);
    assert_eq!(
        put(json!({"action":"save","revision":1,"fields":{"WHATSAPP_TEMPLATE":"minha_escala"}}))
            .await
            .status(),
        StatusCode::NO_CONTENT
    );
    let challenge = || {
        call(
            &pool,
            "GET",
            "/webhooks/whatsapp?hub.mode=subscribe&hub.verify_token=sensitive-hook&hub.challenge=123",
            "",
            None,
        )
    };
    assert_eq!(challenge().await.status(), StatusCode::OK);
    let settings = body(list().await).await;
    assert_eq!(settings["vault"], "ready");
    assert!(!settings.to_string().contains("sensitive-"));
    let stored: Vec<u8> =
        sqlx::query_scalar("SELECT sealed FROM integration_settings WHERE kind='whatsapp'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(!String::from_utf8_lossy(&stored).contains("sensitive-"));
    let item = settings["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["kind"] == "whatsapp")
        .unwrap();
    assert_eq!(item["ready"], true);
    assert_eq!(item["fields"]["WHATSAPP_TEMPLATE"], "minha_escala");
    assert_eq!(settings["history"].as_array().unwrap().len(), 2);
    assert_eq!(
        put(json!({"action":"pause","revision":2})).await.status(),
        StatusCode::NO_CONTENT
    );
    assert_eq!(challenge().await.status(), StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(
        put(json!({"action":"resume","revision":3})).await.status(),
        StatusCode::NO_CONTENT
    );
    assert_eq!(challenge().await.status(), StatusCode::OK);
    assert_eq!(put(json!({"action":"save","revision":4,"fields":{"WPPCONNECT_URL":"http://unknown.invalid"}})).await.status(),StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        put(json!({"action":"reset","revision":4})).await.status(),
        StatusCode::NO_CONTENT
    );
    assert_eq!(challenge().await.status(), StatusCode::SERVICE_UNAVAILABLE);
    let asaas = |v| call(&pool, "PUT", "/api/integrations/asaas", &coord, Some(v));
    let mut prod = json!({"action":"save","revision":0,"fields":{
        "ASAAS_ENVIRONMENT":"production","ASAAS_API_KEY":"$aact_prod_example","ASAAS_WEBHOOK_TOKEN":"token".repeat(8)
    }});
    assert_eq!(
        asaas(prod.clone()).await.status(),
        StatusCode::UNPROCESSABLE_ENTITY
    );
    prod["production"] = json!(true);
    assert_eq!(asaas(prod).await.status(), StatusCode::NO_CONTENT);
    assert_eq!(
        asaas(json!({"action":"save","revision":1,"fields":{"ASAAS_ENVIRONMENT":"sandbox"}}))
            .await
            .status(),
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(
        call(
            &pool,
            "PUT",
            "/api/integrations/esocial",
            &coord,
            Some(json!({
                "action":"save","revision":0,"fields":{"ESOCIAL_CERT_PEM":"/etc/passwd"}
            }))
        )
        .await
        .status(),
        StatusCode::UNPROCESSABLE_ENTITY
    );
    let places = |v| call(&pool, "PUT", "/api/integrations/places", &coord, Some(v));
    assert_eq!(
        places(json!({"action":"save","revision":0,"fields":{"MAP_ZOOM":"20"}}))
            .await
            .status(),
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(
        places(
            json!({"action":"save","revision":0,"fields":{"MAP_ZOOM":"8","MAP_ENABLED":"false"}})
        )
        .await
        .status(),
        StatusCode::NO_CONTENT
    );
    let public = body(call(&pool, "GET", "/api/locations/services", &dp, None).await).await;
    assert_eq!(
        public,
        json!({"zoom":8,"map":false,"cep":true,"search":true})
    );

    sqlx::query("INSERT INTO whatsapp_alert_attempts(shift_id,version,kind,entry_id,channel_revision,suffix,attempt,state)
        VALUES (456,1,'waiting',0,1,'1234',1,'failed')").execute(&pool).await.unwrap();
    let view = body(list().await).await;
    assert_eq!(view["activity"][0]["reference"], 456);
    assert_eq!(view["activity"][0]["state"], "failed");
    assert!(view["activity"][0].get("suffix").is_none());
    sqlx::query("UPDATE users SET access='{\"integracoes\":\"write\"}'::jsonb WHERE login='dp'")
        .execute(&pool)
        .await
        .unwrap();
    let restricted = body(call(&pool, "GET", hub, &dp, None).await).await;
    assert_eq!(restricted["activity"], json!([]));
}
