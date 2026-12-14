use crate::{auth::CurrentUser, timekeeping::PayrollLine};
use axum::{
    Extension, Json,
    extract::{Path, State},
    http::{StatusCode, header},
    response::IntoResponse,
};
use calc::{Amounts, Terms, calculate};
use chrono::{Datelike, NaiveDate};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::{PgConnection, PgPool, Postgres, Transaction};
use std::collections::BTreeMap;

mod calc;
pub mod esocial;
type Error = (StatusCode, &'static str);
const INVALID: StatusCode = StatusCode::UNPROCESSABLE_ENTITY;
const STALE: Error = (
    StatusCode::CONFLICT,
    "A competência ou o ponto mudou. Atualize e confira novamente.",
);
const LOCKED: Error = (StatusCode::CONFLICT, "A competência está fechada.");
fn db(e: sqlx::Error) -> Error {
    eprintln!("Erro na folha: {e}");
    (
        StatusCode::SERVICE_UNAVAILABLE,
        "Não foi possível consultar ou salvar a folha.",
    )
}
fn internal(_: serde_json::Error) -> Error {
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        "Não foi possível ler a competência.",
    )
}
fn date(s: &str) -> Result<NaiveDate, Error> {
    NaiveDate::parse_from_str(s, "%Y-%m-%d")
        .ok()
        .filter(|d| d.to_string() == s && (1..=9999).contains(&d.year()))
        .ok_or((INVALID, "Data inválida."))
}
fn period(month: &str) -> Result<NaiveDate, Error> {
    date(&format!("{month}-01"))
}
fn required(value: &str) -> Result<(), Error> {
    if value.trim().is_empty() || value.chars().count() > 180 {
        return Err((INVALID, "Informe um texto de até 180 caracteres."));
    }
    Ok(())
}
fn fingerprint(lines: &[PayrollLine]) -> Result<String, Error> {
    Ok(hex::encode(Sha256::digest(
        serde_json::to_vec(lines).map_err(internal)?,
    )))
}

#[derive(Serialize, Deserialize, Clone)]
struct Saved {
    terms: Terms,
    checked: Option<String>,
}
#[derive(Serialize, Deserialize, Clone)]
struct Row {
    id: i32,
    name: String,
    role: Option<String>,
    lines: Vec<PayrollLine>,
    worked: i64,
    terms: Option<Terms>,
    amounts: Option<Amounts>,
    reviewed: bool,
    source: String,
}
#[derive(Serialize, Deserialize)]
struct Closure {
    rows: Vec<Row>,
    company: String,
    document: String,
    approval: String,
    closed_at: String,
}
#[derive(Serialize, Deserialize)]
struct Payment {
    id: i32,
    person: i32,
    cents: i64,
    day: String,
    reference: String,
    reversed: bool,
}
#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct Data {
    entries: BTreeMap<i32, Saved>,
    closed: Option<Closure>,
    payments: Vec<Payment>,
}
#[derive(Serialize, sqlx::FromRow)]
struct Person {
    id: i32,
    name: String,
    role: Option<String>,
}
#[derive(Serialize, sqlx::FromRow)]
struct Event {
    name: String,
    description: String,
    at: String,
}
#[derive(Serialize)]
struct Sheet {
    revision: i32,
    closed: bool,
    rows: Vec<Row>,
    people: Vec<Person>,
    payments: Vec<Payment>,
    events: Vec<Event>,
    company: String,
    document: String,
    approval: String,
    closed_at: String,
    environment: Option<i16>,
    batches: Vec<esocial::Batch>,
}
type Tx<'a> = Transaction<'a, Postgres>;
async fn lock(pool: &PgPool, month: NaiveDate, expected: i32) -> Result<(Tx<'_>, Data), Error> {
    let mut tx = pool.begin().await.map_err(db)?;
    sqlx::query("INSERT INTO pay_runs(period) VALUES ($1) ON CONFLICT DO NOTHING")
        .bind(month)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
    let (version, text): (i32, String) =
        sqlx::query_as("SELECT revision,data::text FROM pay_runs WHERE period=$1 FOR UPDATE")
            .bind(month)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
    if version != expected {
        return Err(STALE);
    }
    Ok((tx, serde_json::from_str(&text).map_err(internal)?))
}

async fn active(
    conn: &mut PgConnection,
    month: NaiveDate,
    data: &Data,
) -> Result<(Vec<Row>, Vec<Person>), Error> {
    let lines: Vec<PayrollLine> = sqlx::query_as(include_str!("payroll.sql"))
        .bind(month)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
    let mut groups: BTreeMap<i32, Vec<PayrollLine>> = BTreeMap::new();
    for l in lines {
        groups.entry(l.professional_id).or_default().push(l);
    }
    let people: Vec<Person> =
        sqlx::query_as("SELECT id,name,role FROM professionals ORDER BY lower(name),id")
            .fetch_all(&mut *conn)
            .await
            .map_err(db)?;
    let mut rows = vec![];
    let mut other = vec![];
    for p in people {
        let saved = data.entries.get(&p.id);
        let lines = groups.remove(&p.id).unwrap_or_default();
        if saved.is_none() && lines.is_empty() {
            other.push(p);
            continue;
        }
        let worked = lines.iter().map(|l| l.worked).sum();
        let source = fingerprint(&lines)?;
        let amounts = saved.and_then(|s| calculate(month, worked, &s.terms).ok());
        let reviewed = amounts.is_some() && saved.and_then(|s| s.checked.as_ref()) == Some(&source);
        rows.push(Row {
            id: p.id,
            name: p.name,
            role: p.role,
            lines,
            worked,
            source,
            terms: saved.map(|s| s.terms.clone()),
            amounts,
            reviewed,
        });
    }
    Ok((rows, other))
}
pub async fn get(
    State(pool): State<PgPool>,
    Path(key): Path<String>,
) -> Result<impl IntoResponse, Error> {
    let month = period(&key)?;
    let mut tx = pool.begin().await.map_err(db)?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY")
        .execute(&mut *tx)
        .await
        .map_err(db)?;
    let (revision, raw): (i32, String) =
        sqlx::query_as("SELECT revision,data::text FROM pay_runs WHERE period=$1")
            .bind(month)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .unwrap_or((0, "{}".into()));
    let mut data: Data = serde_json::from_str(&raw).map_err(internal)?;
    let closed = data.closed.is_some();
    let (rows, people, company, document, approval, closed_at) = if let Some(c) = data.closed.take()
    {
        (
            c.rows,
            vec![],
            c.company,
            c.document,
            c.approval,
            c.closed_at,
        )
    } else {
        let (rows, people) = active(&mut tx, month, &data).await?;
        let last:Option<(String,String)>=sqlx::query_as("SELECT data->'closed'->>'company',data->'closed'->>'document' FROM pay_runs WHERE period<$1 AND closed ORDER BY period DESC LIMIT 1")
            .bind(month).fetch_optional(&mut *tx).await.map_err(db)?;
        let (company, document) = last.unwrap_or_default();
        (
            rows,
            people,
            company,
            document,
            String::new(),
            String::new(),
        )
    };
    let events=sqlx::query_as("SELECT u.name,e.description,to_char(e.created_at AT TIME ZONE 'America/Sao_Paulo','DD/MM/YYYY HH24:MI') AS at
        FROM pay_run_events e JOIN users u ON u.id=e.actor WHERE e.period=$1 ORDER BY e.id DESC")
        .bind(month).fetch_all(&mut *tx).await.map_err(db)?;
    let batches = esocial::batches(&mut tx, month).await?;
    tx.commit().await.map_err(db)?;
    Ok((
        [(header::CACHE_CONTROL, "private, no-store")],
        Json(Sheet {
            revision,
            closed,
            rows,
            people,
            payments: data.payments,
            events,
            company,
            document,
            approval,
            closed_at,
            environment: esocial::environment(),
            batches,
        }),
    ))
}

#[derive(Deserialize)]
pub struct Preview {
    person: i32,
    terms: Terms,
}
pub async fn preview(
    State(pool): State<PgPool>,
    Path(key): Path<String>,
    Json(p): Json<Preview>,
) -> Result<Json<Amounts>, Error> {
    let month = period(&key)?;
    let lines: Vec<PayrollLine> = sqlx::query_as(include_str!("payroll.sql"))
        .bind(month)
        .fetch_all(&pool)
        .await
        .map_err(db)?;
    let worked = lines
        .iter()
        .filter(|l| l.professional_id == p.person)
        .map(|l| l.worked)
        .sum();
    Ok(Json(calculate(month, worked, &p.terms)?))
}

#[derive(Deserialize)]
pub struct Edit {
    revision: i32,
    #[serde(flatten)]
    action: Action,
}
#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "lowercase", deny_unknown_fields)]
enum Action {
    Save {
        person: i32,
        source: String,
        terms: Terms,
        review: bool,
    },
    Remove {
        person: i32,
    },
    Close {
        company: String,
        document: String,
        approval: String,
    },
    Reopen {
        reason: String,
    },
    Pay {
        person: i32,
        cents: i64,
        day: String,
        reference: String,
    },
    Reverse {
        id: i32,
        reason: String,
    },
}
async fn history(
    conn: &mut PgConnection,
    month: NaiveDate,
    user: i32,
    message: &str,
    snapshot: Option<String>,
) -> Result<(), Error> {
    sqlx::query(
        "INSERT INTO pay_run_events(period,actor,description,snapshot) VALUES($1,$2,$3,$4::jsonb)",
    )
    .bind(month)
    .bind(user)
    .bind(message)
    .bind(snapshot)
    .execute(conn)
    .await
    .map_err(db)?;
    Ok(())
}
pub async fn change(
    State(pool): State<PgPool>,
    Extension(user): Extension<CurrentUser>,
    Path(key): Path<String>,
    Json(input): Json<Edit>,
) -> Result<StatusCode, Error> {
    let month = period(&key)?;
    let (mut tx, mut data) = lock(&pool, month, input.revision).await?;
    let mut snapshot = None;
    let description = match input.action {
        Action::Save {
            person,
            source,
            terms,
            review,
        } => {
            if data.closed.is_some() {
                return Err(LOCKED);
            }
            let (rows, others) = active(&mut tx, month, &data).await?;
            let row = rows.iter().find(|r| r.id == person);
            let name = row
                .map(|r| &r.name)
                .or_else(|| others.iter().find(|p| p.id == person).map(|p| &p.name))
                .ok_or(STALE)?;
            let lines = row.map_or(&[][..], |r| r.lines.as_slice());
            let current = fingerprint(lines)?;
            if (source.is_empty() && row.is_some()) || (!source.is_empty() && source != current) {
                return Err(STALE);
            }
            let worked = row.map_or(0, |r| r.worked);
            let amounts = calculate(month, worked, &terms)?;
            if review {
                if lines.iter().any(|l| l.pending > 0) {
                    return Err((INVALID, "Encerre as jornadas abertas antes de conferir."));
                }
                if (lines.iter().any(|l| l.gap > 0)
                    || amounts.gross == 0
                    || (worked == 0 && amounts.base > 0))
                    && terms.note.trim().is_empty()
                {
                    return Err((
                        INVALID,
                        "Justifique na observação as lacunas, o valor zerado ou a remuneração sem horas.",
                    ));
                }
            }
            data.entries.insert(
                person,
                Saved {
                    terms,
                    checked: review.then_some(current),
                },
            );
            format!(
                "{} de {name} · #{person}",
                if review { "Conferência" } else { "Rascunho" }
            )
        }
        Action::Remove { person } => {
            if data.closed.is_some() {
                return Err(LOCKED);
            }
            if data.entries.remove(&person).is_none() {
                return Err(STALE);
            }
            format!("Lançamentos removidos · #{person}")
        }
        Action::Close {
            company,
            document,
            approval,
        } => {
            if data.closed.is_some() {
                return Err(LOCKED);
            }
            required(&company)?;
            required(&document)?;
            required(&approval)?;
            if document.chars().filter(char::is_ascii_digit).count() != 14
                || !document
                    .chars()
                    .all(|c| c.is_ascii_digit() || "./-".contains(c))
            {
                return Err((
                    INVALID,
                    "Informe o CNPJ numérico da empresa com 14 dígitos.",
                ));
            }
            // The live report and the frozen rows must describe the same point in time.
            sqlx::query("LOCK TABLE shifts,work_periods,professionals,locations IN SHARE MODE")
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            let (rows, _) = active(&mut tx, month, &data).await?;
            if rows.is_empty() || rows.iter().any(|r| !r.reviewed) {
                return Err((
                    INVALID,
                    "Confira todos os profissionais. Atualize se o ponto mudou.",
                ));
            }
            let now: String = sqlx::query_scalar(
                "SELECT to_char(now() AT TIME ZONE 'America/Sao_Paulo','DD/MM/YYYY HH24:MI')",
            )
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            data.closed = Some(Closure {
                rows,
                company,
                document,
                approval: approval.clone(),
                closed_at: now,
            });
            snapshot = Some(serde_json::to_string(&data.closed).map_err(internal)?);
            format!("Fechamento · {approval}")
        }
        Action::Reopen { reason } => {
            required(&reason)?;
            if data.closed.is_none() {
                return Err(STALE);
            }
            if data.payments.iter().any(|p| !p.reversed) {
                return Err((
                    INVALID,
                    "Há pagamentos registrados. Confira os pagamentos antes de reabrir.",
                ));
            }
            if esocial::has_active(&mut tx, month).await? {
                return Err((
                    INVALID,
                    "Há um lote eSocial em processamento, incerto ou aceito. Concilie antes de reabrir.",
                ));
            }
            data.closed = None;
            for s in data.entries.values_mut() {
                s.checked = None;
            }
            format!("Reabertura · {reason}")
        }
        Action::Pay {
            person,
            cents,
            day,
            reference,
        } => {
            required(&reference)?;
            let paid_on = date(&day)?;
            let today: NaiveDate =
                sqlx::query_scalar("SELECT (now() AT TIME ZONE 'America/Sao_Paulo')::date")
                    .fetch_one(&mut *tx)
                    .await
                    .map_err(db)?;
            if paid_on > today {
                return Err((INVALID, "A data de pagamento não pode ser futura."));
            }
            let row = data
                .closed
                .as_ref()
                .and_then(|c| c.rows.iter().find(|r| r.id == person))
                .ok_or(STALE)?;
            let net = row.amounts.as_ref().ok_or(STALE)?.net;
            let paid: i64 = data
                .payments
                .iter()
                .filter(|p| p.person == person && !p.reversed)
                .map(|p| p.cents)
                .sum();
            if !(1..=net - paid).contains(&cents) {
                return Err((INVALID, "O valor deve ser positivo e respeitar o saldo."));
            }
            data.payments.push(Payment {
                id: input.revision + 1,
                person,
                cents,
                day,
                reference: reference.clone(),
                reversed: false,
            });
            format!("Pagamento de {} · {reference}", row.name)
        }
        Action::Reverse { id, reason } => {
            required(&reason)?;
            let p = data
                .payments
                .iter_mut()
                .find(|p| p.id == id && !p.reversed)
                .ok_or(STALE)?;
            p.reversed = true;
            format!("Estorno do registro #{id} · {reason}")
        }
    };
    sqlx::query("UPDATE pay_runs SET revision=revision+1,closed=$2,data=$3::jsonb WHERE period=$1")
        .bind(month)
        .bind(data.closed.is_some())
        .bind(serde_json::to_string(&data).map_err(internal)?)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
    history(&mut tx, month, user.id, &description, snapshot).await?;
    tx.commit().await.map_err(db)?;
    Ok(StatusCode::NO_CONTENT)
}
