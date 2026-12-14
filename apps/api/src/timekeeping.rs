use crate::auth::{CurrentUser, WORKER};
use axum::{
    Extension, Json,
    extract::{Path, Query, State},
    http::StatusCode,
};
use chrono::{NaiveDate, NaiveDateTime};
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, PgPool};

type Error = (StatusCode, &'static str);
const INVALID: StatusCode = StatusCode::UNPROCESSABLE_ENTITY;
const STALE: Error = (
    StatusCode::PRECONDITION_FAILED,
    "O plantão ou a jornada mudou. Atualize a tela.",
);
const DENIED: Error = (
    StatusCode::FORBIDDEN,
    "Somente o profissional escalado pode marcar o próprio ponto.",
);
const OVERLAP: Error = (
    StatusCode::CONFLICT,
    "Já há uma jornada aberta ou sobreposta para o profissional ou o plantão.",
);

pub fn protected_plan(error: &sqlx::Error) -> Option<Error> {
    let db = error.as_database_error()?;
    if db.code().as_deref() == Some("HC001") {
        Some((
            INVALID,
            "Há ponto registrado neste plantão. Preserve a escala e ajuste a jornada em Ponto.",
        ))
    } else if db.constraint() == Some("work_periods_shift_id_fkey") {
        Some((
            INVALID,
            "Plantões com histórico de ponto não podem ser excluídos.",
        ))
    } else {
        None
    }
}

fn db(error: sqlx::Error) -> Error {
    if let Some(e) = error.as_database_error() {
        if e.is_unique_violation() {
            return OVERLAP;
        }
        if e.is_check_violation() {
            return (
                INVALID,
                "Confira a ordem dos horários. Cada marcação deve ser posterior à anterior.",
            );
        }
    }
    eprintln!("Falha ao processar jornada: {error}");
    (
        StatusCode::SERVICE_UNAVAILABLE,
        "Não foi possível processar a jornada.",
    )
}

#[derive(Deserialize)]
pub struct Day {
    day: String,
}

#[derive(Serialize, sqlx::FromRow)]
pub struct Record {
    id: i32,
    version: i32,
    professional_id: i32,
    professional: String,
    location: String,
    starts_at: String,
    ends_at: String,
    started: bool,
    ended: bool,
    needs_coverage: bool,
    can_enter: bool,
    periods: serde_json::Value,
}

pub(crate) async fn worker_id(pool: &PgPool, user: &CurrentUser) -> Result<i32, Error> {
    if user.role != WORKER {
        return Err(DENIED);
    }
    sqlx::query_scalar(
        "SELECT professional_id FROM users WHERE id=$1 AND active AND role='profissional'",
    )
    .bind(user.id)
    .fetch_optional(pool)
    .await
    .map_err(db)?
    .ok_or(DENIED)
}

pub async fn list(
    State(pool): State<PgPool>,
    Extension(user): Extension<CurrentUser>,
    Query(input): Query<Day>,
) -> Result<Json<Vec<Record>>, Error> {
    let person = if user.role == WORKER {
        Some(worker_id(&pool, &user).await?)
    } else if user.level("ponto") == crate::auth::Level::None {
        return Err((StatusCode::FORBIDDEN, "Você não tem acesso a esta área."));
    } else {
        None
    };
    sqlx::query_as(include_str!("time_list.sql"))
        .bind(
            NaiveDate::parse_from_str(&input.day, "%Y-%m-%d")
                .map_err(|_| (INVALID, "Data inválida."))?,
        )
        .bind(person)
        .bind(user.role != "dp")
        .fetch_all(&pool)
        .await
        .map(Json)
        .map_err(db)
}

#[derive(Deserialize)]
pub struct Month {
    month: String,
}

#[derive(Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct PayrollLine {
    pub(crate) professional_id: i32,
    pub(crate) professional: String,
    pub(crate) shift_id: i32,
    pub(crate) location: String,
    pub(crate) starts_at: String,
    pub(crate) ends_at: String,
    pub(crate) planned: i64,
    pub(crate) worked: i64,
    pub(crate) paused: i64,
    pub(crate) completed: i64,
    pub(crate) pending: i64,
    pub(crate) gap: i64,
    pub(crate) ended: bool,
}

pub async fn payroll(
    State(pool): State<PgPool>,
    Query(input): Query<Month>,
) -> Result<Json<Vec<PayrollLine>>, Error> {
    let month = NaiveDate::parse_from_str(&format!("{}-01", input.month), "%Y-%m-%d")
        .map_err(|_| (INVALID, "Selecione uma competência válida."))?;
    sqlx::query_as(include_str!("payroll.sql"))
        .bind(month)
        .fetch_all(&pool)
        .await
        .map(Json)
        .map_err(db)
}

fn reason(value: &str) -> Result<&str, Error> {
    let value = value.trim();
    if !(1..=500).contains(&value.chars().count()) {
        return Err((INVALID, "Informe a justificativa em até 500 caracteres."));
    }
    Ok(value)
}

#[derive(Deserialize)]
pub struct Void {
    reason: String,
}

pub async fn void_period(
    State(pool): State<PgPool>,
    Extension(user): Extension<CurrentUser>,
    Path(id): Path<i32>,
    Json(input): Json<Void>,
) -> Result<StatusCode, Error> {
    sqlx::query(
        "UPDATE work_periods SET voided_at=clock_timestamp(), voided_by=$2, void_reason=$3
                 WHERE id=$1 AND voided_at IS NULL RETURNING id",
    )
    .bind(id)
    .bind(user.id)
    .bind(reason(&input.reason)?)
    .fetch_optional(&pool)
    .await
    .map_err(db)?
    .ok_or(STALE)?;
    Ok(StatusCode::NO_CONTENT)
}

// Lock in the same order as scheduling. Check both dimensions in a fresh
// statement after the locks: a shift can have consecutive workers, never two at once.
async fn lock_assignment(
    conn: &mut PgConnection,
    shift: i32,
    version: i32,
    person: i32,
) -> Result<i32, Error> {
    sqlx::query("SELECT id FROM professionals WHERE id=$1 FOR NO KEY UPDATE")
        .bind(person)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?
        .ok_or((INVALID, "Profissional não encontrado."))?;
    sqlx::query_scalar("SELECT professional_id FROM shifts WHERE id=$1 AND version=$2 FOR UPDATE")
        .bind(shift)
        .bind(version)
        .fetch_optional(conn)
        .await
        .map_err(db)?
        .ok_or(STALE)
}

#[derive(Deserialize)]
pub struct Manual {
    version: i32,
    professional_id: i32,
    entered_at: String,
    paused_at: Option<String>,
    resumed_at: Option<String>,
    exited_at: String,
    reason: String,
}

fn local(value: &str) -> Result<NaiveDateTime, Error> {
    NaiveDateTime::parse_from_str(value, "%Y-%m-%dT%H:%M:%S")
        .or_else(|_| NaiveDateTime::parse_from_str(value, "%Y-%m-%dT%H:%M"))
        .map_err(|_| (INVALID, "Informe data e hora válidas."))
}

pub async fn manual(
    State(pool): State<PgPool>,
    Extension(user): Extension<CurrentUser>,
    Path(id): Path<i32>,
    Json(input): Json<Manual>,
) -> Result<StatusCode, Error> {
    let entry = local(&input.entered_at)?;
    let exit = local(&input.exited_at)?;
    let pause = input.paused_at.as_deref().map(local).transpose()?;
    let resume = input.resumed_at.as_deref().map(local).transpose()?;
    let reason = reason(&input.reason)?;
    if entry >= exit
        || !match (pause, resume) {
            (None, None) => true,
            (Some(a), Some(b)) => entry < a && a < b && b < exit,
            _ => false,
        }
    {
        return Err((
            INVALID,
            "Confira a ordem de entrada, intervalo, retorno e saída.",
        ));
    }
    let mut tx = pool.begin().await.map_err(db)?;
    lock_assignment(&mut tx, id, input.version, input.professional_id).await?;
    let (valid,conflict):(bool,bool)=sqlx::query_as(
        "WITH t AS (SELECT $3::timestamp AT TIME ZONE 'America/Sao_Paulo' AS a,
                           $4::timestamp AT TIME ZONE 'America/Sao_Paulo' AS b)
         SELECT t.b<=clock_timestamp() AND t.a<s.ends_at AND t.b>s.starts_at,
           EXISTS(SELECT 1 FROM work_periods w WHERE (w.shift_id=$1 OR w.professional_id=$2)
              AND w.voided_at IS NULL AND w.entered_at<t.b AND (w.exited_at IS NULL OR w.exited_at>t.a))
         FROM shifts s CROSS JOIN t WHERE s.id=$1"
    ).bind(id).bind(input.professional_id).bind(entry).bind(exit).fetch_one(&mut *tx).await.map_err(db)?;
    if !valid {
        return Err((
            INVALID,
            "O período deve coincidir ao menos em parte com o plantão e não pode estar no futuro.",
        ));
    }
    if conflict {
        return Err(OVERLAP);
    }
    sqlx::query(
        "INSERT INTO work_periods(shift_id,professional_id,recorded_by,manual_reason,entered_at,paused_at,resumed_at,exited_at)
         VALUES ($1,$2,$3,$4,$5::timestamp AT TIME ZONE 'America/Sao_Paulo',
            $6::timestamp AT TIME ZONE 'America/Sao_Paulo',$7::timestamp AT TIME ZONE 'America/Sao_Paulo',
            $8::timestamp AT TIME ZONE 'America/Sao_Paulo')"
    ).bind(id).bind(input.professional_id).bind(user.id).bind(reason)
        .bind(entry).bind(pause).bind(resume).bind(exit).execute(&mut *tx).await.map_err(db)?;
    tx.commit().await.map_err(db)?;
    Ok(StatusCode::CREATED)
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Enter,
    Pause,
    Resume,
    Exit,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Punch {
    version: i32,
    action: Action,
    period_id: Option<i32>,
}

pub async fn punch(
    State(pool): State<PgPool>,
    Extension(user): Extension<CurrentUser>,
    Path(id): Path<i32>,
    Json(input): Json<Punch>,
) -> Result<StatusCode, Error> {
    let person = worker_id(&pool, &user).await?;
    let mut tx = pool.begin().await.map_err(db)?;
    let assigned = lock_assignment(&mut tx, id, input.version, person).await?;
    if assigned != person {
        return Err(DENIED);
    }
    let sql = match input.action {
        Action::Enter => {
            let conflict: bool = sqlx::query_scalar(
                "SELECT EXISTS(SELECT 1 FROM work_periods WHERE (professional_id=$1 OR shift_id=$2)
                 AND voided_at IS NULL AND exited_at IS NULL)"
            ).bind(person).bind(id).fetch_one(&mut *tx).await.map_err(db)?;
            if conflict { return Err(OVERLAP); }
            "INSERT INTO work_periods(shift_id,professional_id,recorded_by,entered_at)
             SELECT s.id,$2,$3,date_trunc('second',clock_timestamp()) FROM shifts s
             WHERE s.id=$1 AND s.ends_at>clock_timestamp()
               AND (s.starts_at AT TIME ZONE 'America/Sao_Paulo')::date <= (clock_timestamp() AT TIME ZONE 'America/Sao_Paulo')::date
               AND NOT EXISTS (SELECT 1 FROM coverage_queue WHERE id=$1)
               AND $4::integer IS NOT DISTINCT FROM (SELECT max(id) FROM work_periods WHERE shift_id=$1 AND professional_id=$2)"
        }
        Action::Pause=>"UPDATE work_periods SET paused_at=date_trunc('second',clock_timestamp())
            WHERE shift_id=$1 AND professional_id=$2 AND recorded_by=$3 AND id=$4
            AND voided_at IS NULL AND exited_at IS NULL AND paused_at IS NULL",
        Action::Resume=>"UPDATE work_periods SET resumed_at=date_trunc('second',clock_timestamp())
            WHERE shift_id=$1 AND professional_id=$2 AND recorded_by=$3 AND id=$4
            AND voided_at IS NULL AND exited_at IS NULL AND paused_at IS NOT NULL AND resumed_at IS NULL",
        Action::Exit=>"UPDATE work_periods SET exited_at=date_trunc('second',clock_timestamp())
            WHERE shift_id=$1 AND professional_id=$2 AND recorded_by=$3 AND id=$4
            AND voided_at IS NULL AND exited_at IS NULL AND (paused_at IS NULL OR resumed_at IS NOT NULL)"
    };
    let period: i32 = sqlx::query_scalar(&format!("{sql} RETURNING id"))
        .bind(id)
        .bind(person)
        .bind(user.id)
        .bind(input.period_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or(STALE)?;
    if matches!(input.action, Action::Enter | Action::Exit) {
        let action = if matches!(input.action, Action::Enter) {
            "enter"
        } else {
            "exit"
        };
        sqlx::query(
            "INSERT INTO punch_checks(period_id,action,geo_version,radius_m)
             SELECT $1,$2,l.geo_version,l.radius_m FROM shifts s JOIN locations l ON l.id=s.location_id
             WHERE s.id=$3 AND l.radius_m IS NOT NULL"
        ).bind(period).bind(action).bind(id).execute(&mut *tx).await.map_err(db)?;
    }
    tx.commit().await.map_err(db)?;
    Ok(StatusCode::NO_CONTENT)
}
