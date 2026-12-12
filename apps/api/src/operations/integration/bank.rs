use super::*;
use chrono::NaiveDate;

#[derive(Deserialize)]
pub struct Link {
    payment_id: String,
    sandbox: bool,
    customer: String,
}

pub async fn link(
    State(pool): State<PgPool>,
    Extension(user): Extension<CurrentUser>,
    Path(id): Path<i32>,
    Json(input): Json<Link>,
) -> Result<StatusCode, Error> {
    let provider = Provider::configured()?;
    if provider.sandbox != input.sandbox {
        return Err(OFF);
    }
    let data = provider.get(Kind::Bank, input.payment_id.trim()).await?;
    if data["customer"] != input.customer.trim() {
        return Err(MISMATCH);
    }
    apply(
        &pool,
        &provider,
        id,
        &data,
        Audit {
            source: "link",
            actor: Some(user.id),
            event_id: None,
        },
    )
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(sqlx::FromRow)]
struct Charge {
    reference: String,
    due_on: NaiveDate,
    cents: i64,
    closed: bool,
    bank_payment_id: Option<String>,
    bank_customer: Option<String>,
    bank_settled: bool,
    received_on: Option<NaiveDate>,
    today: NaiveDate,
}

pub(super) async fn apply(
    pool: &PgPool,
    provider: &Provider,
    id: i32,
    data: &Value,
    audit: Audit<'_>,
) -> Result<(), Error> {
    let payment = data["id"]
        .as_str()
        .filter(|s| identifier(s, "pay_"))
        .ok_or(MISMATCH)?;
    let customer = data["customer"]
        .as_str()
        .filter(|s| identifier(s, "cus_"))
        .ok_or(MISMATCH)?;
    let link = audit.source == "link";
    let mut tx = pool.begin().await.map_err(db)?;
    let charge:Charge=sqlx::query_as("SELECT 'hc-' || request_id AS reference,due_on,cents,closed_at IS NOT NULL AS closed,
        bank_payment_id,bank_customer,bank_settled,received_on,(now() AT TIME ZONE 'America/Sao_Paulo')::date AS today
        FROM charges WHERE id=$1 AND sandbox=$2 FOR UPDATE")
        .bind(id).bind(provider.sandbox).fetch_optional(&mut *tx).await.map_err(db)?.ok_or(CHANGED)?;
    if link {
        if charge.closed || charge.bank_payment_id.is_some() {
            return Err(CHANGED);
        }
        let different: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM service_invoices WHERE charge_id=$1 AND customer<>'' AND customer<>$2)",
        )
        .bind(id)
        .bind(customer)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if different {
            return Err(MISMATCH);
        }
    } else if charge.bank_payment_id.as_deref() != Some(payment) {
        return Err(CHANGED);
    }
    let matched = data["externalReference"] == charge.reference
        && data["dueDate"] == charge.due_on.to_string()
        && (link || charge.bank_customer.as_deref() == Some(customer))
        && cents(&data["value"]) == Some(charge.cents)
        && (data["originalValue"].is_null() || cents(&data["originalValue"]) == Some(charge.cents))
        && matches!(data["billingType"].as_str(), Some("BOLETO" | "PIX"))
        && data["deleted"] != true
        && data["refunds"].as_array().is_none_or(Vec::is_empty);
    if link && !matched {
        return Err(MISMATCH);
    }
    let paid = data["paymentDate"]
        .as_str()
        .and_then(|s| date(s).ok())
        .filter(|d| *d <= charge.today);
    let status = match data["status"].as_str() {
        Some("RECEIVED")
            if matched
                && paid.is_some()
                && (!charge.closed || (charge.bank_settled && paid == charge.received_on)) =>
        {
            "settled"
        }
        Some("PENDING" | "OVERDUE" | "CONFIRMED" | "AWAITING_RISK_ANALYSIS")
            if matched && !charge.closed =>
        {
            "pending"
        }
        _ => "review",
    };
    if !audit.record(&mut tx, id, Kind::Bank, status).await? {
        return Ok(());
    }
    // A refund or discrepancy after settlement is flagged for review, never silently undone.
    let settle = status == "settled" && !charge.closed;
    sqlx::query("UPDATE charges SET bank_status=$2,bank_checked_at=clock_timestamp(),
        bank_payment_id=$3,bank_customer=coalesce(bank_customer,$4),
        bank_linked_by=coalesce(bank_linked_by,$5),bank_linked_at=coalesce(bank_linked_at,clock_timestamp()),
        bank_settled=bank_settled OR $6, received_on=CASE WHEN $6 THEN $7 ELSE received_on END,
        closed_at=CASE WHEN $6 THEN clock_timestamp() ELSE closed_at END WHERE id=$1")
        .bind(id).bind(status).bind(payment).bind(customer).bind(audit.actor).bind(settle).bind(paid)
        .execute(&mut *tx).await.map_err(db)?;
    tx.commit().await.map_err(db)?;
    Ok(())
}
