use super::*;

#[derive(Serialize, sqlx::FromRow)]
pub(super) struct Document {
    revision: i32,
    state: String,
    customer: String,
    service_code: String,
    nbs_code: String,
    service_name: String,
    description: String,
    notes: String,
    effective_date: String,
    external_id: Option<String>,
    number: Option<String>,
    updated_by: String,
}
pub(super) async fn document(pool: &PgPool, id: i32) -> Result<Option<Document>, Error> {
    sqlx::query_as("SELECT n.revision,n.state,n.customer,n.service_code,n.nbs_code,n.service_name,n.description,n.notes,
        to_char(n.effective_date,'YYYY-MM-DD') AS effective_date,n.external_id,n.number,u.name AS updated_by
        FROM service_invoices n JOIN users u ON u.id=n.updated_by WHERE charge_id=$1")
        .bind(id).fetch_optional(pool).await.map_err(db)
}

#[derive(Deserialize)]
pub struct Draft {
    revision: i32,
    customer: String,
    service_code: String,
    #[serde(default)]
    nbs_code: String,
    service_name: String,
    description: String,
    notes: String,
    effective_date: String,
}

pub async fn draft(
    State(pool): State<PgPool>,
    Extension(user): Extension<CurrentUser>,
    Path(id): Path<i32>,
    Json(input): Json<Draft>,
) -> Result<StatusCode, Error> {
    let customer = input.customer.trim();
    if !customer.is_empty() && !identifier(customer, "cus_") {
        return Err(INVALID_ID);
    }
    let mut tx = pool.begin().await.map_err(db)?;
    let sandbox: bool = sqlx::query_scalar(
        "SELECT sandbox FROM charges WHERE id=$1 AND (sandbox OR $3) AND cancellation IS NULL
        AND (bank_customer IS NULL OR bank_customer=$2) FOR UPDATE",
    )
    .bind(id)
    .bind(customer)
    .bind(Provider::configured().is_ok_and(|p| !p.sandbox))
    .fetch_optional(&mut *tx)
    .await
    .map_err(db)?
    .ok_or(CHANGED)?;
    let current: Option<(String, i32)> =
        sqlx::query_as("SELECT state,revision FROM service_invoices WHERE charge_id=$1 FOR UPDATE")
            .bind(id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
    if current.as_ref().is_some_and(|(s, _)| s != "draft")
        || input.revision != current.map_or(0, |(_, r)| r)
    {
        return Err(CHANGED);
    }
    let nbs = input.nbs_code.trim();
    if nbs.len() > 20 || !nbs.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
        return Err((INVALID, "Confira o código NBS."));
    }
    sqlx::query("INSERT INTO service_invoices AS n
        (charge_id,sandbox,customer,service_code,service_name,description,notes,effective_date,updated_by,nbs_code)
        VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)
        ON CONFLICT (charge_id) DO UPDATE SET customer=excluded.customer,service_code=excluded.service_code,
            nbs_code=excluded.nbs_code,
            service_name=excluded.service_name,description=excluded.description,notes=excluded.notes,
            effective_date=excluded.effective_date,updated_by=excluded.updated_by,updated_at=clock_timestamp(),
            revision=n.revision+1")
        .bind(id).bind(sandbox).bind(customer).bind(text(&input.service_code,50)?).bind(text(&input.service_name,160)?)
        .bind(text(&input.description,1000)?).bind(text(&input.notes,500)?).bind(date(&input.effective_date)?)
        .bind(user.id).bind(nbs).execute(&mut *tx).await.map_err(db)?;
    tx.commit().await.map_err(db)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
pub struct Issue {
    revision: i32,
    sandbox: bool,
    taxes: Value,
    confirmed: bool,
    production: Option<String>,
}

pub async fn issue(
    State(pool): State<PgPool>,
    Extension(user): Extension<CurrentUser>,
    Path(id): Path<i32>,
    Json(input): Json<Issue>,
) -> Result<StatusCode, Error> {
    submit(&pool, &Provider::configured()?, id, user.id, input).await
}

pub(super) async fn submit(
    pool: &PgPool,
    provider: &Provider,
    id: i32,
    user: i32,
    input: Issue,
) -> Result<StatusCode, Error> {
    if (!input.sandbox && input.production.as_deref() != Some("EMITIR"))
        || !input.confirmed
        || provider.sandbox != input.sandbox
        || provider.taxes.as_ref() != Some(&input.taxes)
    {
        return Err((
            StatusCode::CONFLICT,
            "Confira o ambiente e os tributos antes de solicitar a emissão.",
        ));
    }
    let mut tx = pool.begin().await.map_err(db)?;
    let (reference,amount):(String,i64)=sqlx::query_as(
        "SELECT 'hc-nf-' || request_id,cents FROM charges WHERE id=$1 AND sandbox=$2 AND cancellation IS NULL FOR UPDATE")
        .bind(id).bind(input.sandbox).fetch_optional(&mut *tx).await.map_err(db)?.ok_or(CHANGED)?;
    // Reserve once before any network request. An uncertain response requires a read, never a second POST.
    let doc:Document=sqlx::query_as("UPDATE service_invoices SET state='sending',requested_by=$2,
        requested_at=clock_timestamp(),taxes=$3::jsonb WHERE charge_id=$1 AND revision=$4 AND state='draft'
        RETURNING revision,state,customer,service_code,nbs_code,service_name,description,notes,
        to_char(effective_date,'YYYY-MM-DD') AS effective_date,external_id,number,''::text AS updated_by")
        .bind(id).bind(user).bind(input.taxes.to_string()).bind(input.revision)
        .fetch_optional(&mut *tx).await.map_err(db)?.ok_or(CHANGED)?;
    if !identifier(&doc.customer, "cus_") {
        return Err((
            INVALID,
            "Informe o identificador do tomador no Asaas antes de emitir.",
        ));
    }
    let parts: Vec<_> = doc.service_code.split('.').collect();
    if !matches!(parts.len(), 3 | 4)
        || !parts.iter().enumerate().all(|(i, v)| {
            v.len() == if i == 3 { 3 } else { 2 } && v.bytes().all(|b| b.is_ascii_digit())
        })
    {
        return Err((
            INVALID,
            "Confira o código do serviço no padrão nacional e o complemento municipal, se houver.",
        ));
    }
    let audit = Audit {
        source: "issue",
        actor: Some(user),
        event_id: None,
    };
    audit.record(&mut tx, id, Kind::Invoice, "sending").await?;
    tx.commit().await.map_err(db)?;
    let mut payload = json!({
        "customer":doc.customer,"externalReference":reference,"serviceDescription":doc.description,
        "observations":doc.notes,"value": amount as f64/100.0,"deductions":0,"effectiveDate":doc.effective_date,
        "municipalServiceCode":doc.service_code,"municipalServiceName":doc.service_name,
        "updatePayment":false,"taxes":input.taxes
    });
    if !doc.nbs_code.is_empty() {
        payload["nbsCode"] = json!(doc.nbs_code)
    }
    let response = provider
        .request(reqwest::Method::POST, "invoices")
        .json(&payload)
        .send()
        .await;
    let mut rejected = false;
    if let Ok(res) = response {
        rejected = matches!(res.status().as_u16(), 400 | 401 | 403 | 422);
        if res.status().is_success()
            && let Ok(body) = res.json::<Value>().await
            && apply(pool, provider, id, &body, audit).await.is_ok()
        {
            return Ok(StatusCode::ACCEPTED);
        }
    }
    let mut tx = pool.begin().await.map_err(db)?;
    let state = if rejected { "draft" } else { "unknown" };
    let result = sqlx::query(
        "UPDATE service_invoices SET state=$2,revision=revision+1
        WHERE charge_id=$1 AND state='sending' AND external_id IS NULL",
    )
    .bind(id)
    .bind(state)
    .execute(&mut *tx)
    .await
    .map_err(db)?;
    if result.rows_affected() == 1 {
        Audit {
            source: "issue",
            actor: Some(user),
            event_id: None,
        }
        .record(
            &mut tx,
            id,
            Kind::Invoice,
            if rejected { "rejected" } else { "unknown" },
        )
        .await?;
    }
    tx.commit().await.map_err(db)?;
    Err((
        StatusCode::CONFLICT,
        if rejected {
            "O Asaas rejeitou a solicitação. Revise o rascunho e a conta fiscal."
        } else {
            "Envio sem confirmação. Consulte o Asaas e recupere pelo ID da nota. Não reenvie."
        },
    ))
}

pub(super) async fn apply(
    pool: &PgPool,
    provider: &Provider,
    id: i32,
    data: &Value,
    audit: Audit<'_>,
) -> Result<(), Error> {
    let external = data["id"]
        .as_str()
        .filter(|s| identifier(s, "inv_"))
        .ok_or(MISMATCH)?;
    let state = match data["status"].as_str() {
        Some("SCHEDULED") => "scheduled",
        Some("SYNCHRONIZED") => "processing",
        Some("AUTHORIZED") => "authorized",
        Some("ERROR") => "error",
        Some("PROCESSING_CANCELLATION") => "cancelling",
        Some("CANCELED") => "cancelled",
        Some("CANCELLATION_DENIED") => "denied",
        _ => return Err(MISMATCH),
    };
    let mut tx = pool.begin().await.map_err(db)?;
    let (old,stored,customer,amount,reference):(String,Option<String>,String,i64,String)=sqlx::query_as(
        "SELECT n.state,n.external_id,n.customer,c.cents,'hc-nf-' || c.request_id FROM service_invoices n
         JOIN charges c ON c.id=n.charge_id WHERE n.charge_id=$1 AND n.sandbox=$2 FOR UPDATE OF n")
        .bind(id).bind(provider.sandbox).fetch_optional(&mut *tx).await.map_err(db)?.ok_or(CHANGED)?;
    if old == "draft"
        || stored.as_deref().is_some_and(|v| v != external)
        || data["customer"] != customer
        || cents(&data["value"]) != Some(amount)
        || (!data["externalReference"].is_null() && data["externalReference"] != reference)
        || (stored.is_none() && audit.source != "issue" && data["externalReference"] != reference)
    {
        return Err(MISMATCH);
    }
    // An older response can finish after an authorization or cancellation.
    if old == "cancelled"
        || (matches!(old.as_str(), "authorized" | "denied" | "cancelling")
            && !matches!(state, "authorized" | "cancelling" | "cancelled" | "denied"))
        || (old == "processing" && state == "scheduled")
    {
        return Ok(());
    }
    if !audit.record(&mut tx, id, Kind::Invoice, state).await? {
        return Ok(());
    }
    let number = match &data["number"] {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    };
    sqlx::query(
        "UPDATE service_invoices SET external_id=$2,state=$3,number=coalesce($4,number),
        checked_at=clock_timestamp() WHERE charge_id=$1",
    )
    .bind(id)
    .bind(external)
    .bind(state)
    .bind(number)
    .execute(&mut *tx)
    .await
    .map_err(db)?;
    tx.commit().await.map_err(db)?;
    Ok(())
}
