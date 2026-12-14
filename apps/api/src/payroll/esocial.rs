//! Direct SOAP transport for a signed periodic event supplied by accounting.
//! The server never signs on behalf of an employee and never auto-retries a submission.
use super::*;
use roxmltree::{Document, Node};
use std::time::Duration;

const OFF: Error = (
    StatusCode::SERVICE_UNAVAILABLE,
    "Confira ambiente, transmissor e certificado do eSocial na Central de Integrações.",
);
const BAD: Error = (
    INVALID,
    "Confira o XML assinado, a empresa, a competência e o ambiente do evento S-1200, S-1210 ou S-1299.",
);
const UNCERTAIN: Error = (
    StatusCode::BAD_GATEWAY,
    "Retorno incerto. Confira o protocolo no eSocial antes de qualquer novo envio.",
);
const DS: &str = "http://www.w3.org/2000/09/xmldsig#";
#[derive(Serialize, sqlx::FromRow)]
pub(super) struct Batch {
    id: i32,
    environment: i16,
    status: String,
    message: String,
    protocol: Option<String>,
    receipts: Option<String>,
    event_ids: Vec<String>,
}
pub(super) async fn batches(conn: &mut PgConnection, m: NaiveDate) -> Result<Vec<Batch>, Error> {
    sqlx::query_as("SELECT id,environment,status,message,protocol,receipts,event_ids FROM esocial_batches WHERE period=$1 ORDER BY id DESC")
        .bind(m).fetch_all(conn).await.map_err(db)
}
pub(super) async fn has_active(conn: &mut PgConnection, m: NaiveDate) -> Result<bool, Error> {
    sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM esocial_batches WHERE period=$1 AND environment=1 AND status!='rejected')")
        .bind(m).fetch_one(conn).await.map_err(db)
}
fn digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}
pub(super) fn environment() -> Option<i16> {
    let env = match crate::integrations::setting("ESOCIAL_AMBIENTE").ok()?.as_str() {
        "restrita" => 2,
        "producao" => 1,
        _ => return None,
    };
    let transmitter = crate::integrations::setting("ESOCIAL_TRANSMISSOR").ok()?;
    (matches!(transmitter.len(), 11 | 14)
        && digits(&transmitter)
        && crate::integrations::setting("ESOCIAL_CERT").is_ok())
    .then_some(env)
}

pub(crate) async fn probe() -> Result<&'static str, Error> {
    let service = Service::load()?;
    let host = if service.env == 2 { "producaorestrita" } else { "consulta" };
    let url = format!("https://webservices.{host}.esocial.gov.br/servicos/empregador/consultarloteeventos/WsConsultarLoteEventos.svc?wsdl");
    if !service.client.get(url).send().await.is_ok_and(|r| r.status().is_success()) {
        return Err((StatusCode::BAD_GATEWAY,"Falha na consulta ao eSocial. Verifique ambiente, certificado e disponibilidade."));
    }
    Ok("Serviço de consulta acessível com o certificado. Nenhum evento enviado.")
}

struct Service {
    env: i16,
    transmitter: String,
    client: reqwest::Client,
}
impl Service {
    fn load() -> Result<Self, Error> {
        let env = environment().ok_or(OFF)?;
        let transmitter = crate::integrations::setting("ESOCIAL_TRANSMISSOR").map_err(|_| OFF)?;
        let pem = crate::integrations::setting("ESOCIAL_CERT").map_err(|_| OFF)?.into_bytes();
        let identity = reqwest::Identity::from_pem(&pem).map_err(|_| OFF)?;
        let client = reqwest::Client::builder()
            .identity(identity)
            .timeout(Duration::from_secs(35))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|_| OFF)?;
        Ok(Self {
            env,
            transmitter,
            client,
        })
    }
    async fn send(&self, query: bool, body: String) -> Result<Response, Error> {
        let (op, domain, suffix, field) = if query {
            (
                "ConsultarLoteEventos",
                "consulta",
                "/consulta/retornoProcessamento",
                "consulta",
            )
        } else {
            ("EnviarLoteEventos", "envio", "", "loteEventos")
        };
        let host = if self.env == 2 {
            "producaorestrita"
        } else {
            domain
        };
        let url = format!(
            "https://webservices.{host}.esocial.gov.br/servicos/empregador/{}/Ws{op}.svc",
            op.to_lowercase()
        );
        let ns = format!(
            "http://www.esocial.gov.br/servicos/empregador/lote/eventos/envio{suffix}/v1_1_0"
        );
        let doc = format!(
            r#"<s:Envelope xmlns:s="http://schemas.xmlsoap.org/soap/envelope/"><s:Body><{op} xmlns="{ns}"><{field}>{body}</{field}></{op}></s:Body></s:Envelope>"#
        );
        let response = self
            .client
            .post(url)
            .header("Content-Type", "text/xml; charset=utf-8")
            .header("SOAPAction", format!(r#""{ns}/Servico{op}/{op}""#))
            .body(doc)
            .send()
            .await
            .map_err(|_| UNCERTAIN)?
            .error_for_status()
            .map_err(|_| UNCERTAIN)?;
        let text = response.text().await.map_err(|_| UNCERTAIN)?;
        parse(&text, query)
    }
}
fn value<'a>(node: Node<'a, 'a>, name: &str) -> Option<&'a str> {
    node.descendants()
        .find(|n| n.tag_name().name() == name)?
        .text()
        .map(str::trim)
}
fn event(
    text: &str,
    month: &str,
    environment: i16,
    employer: &str,
    transmitter: &str,
) -> Result<(String, String, String), Error> {
    if text.len() > 700000 || !digits(employer) || employer.len() != 14 || !digits(transmitter) {
        return Err(BAD);
    }
    let doc = Document::parse(text).map_err(|_| BAD)?;
    let root = doc.root_element();
    let mut children = root.children().filter(Node::is_element);
    let evt = children.next().ok_or(BAD)?;
    let kind = evt.tag_name().name();
    let ns = format!("http://www.esocial.gov.br/schema/evt/{kind}/v_S_01_03_00");
    let code = match kind {
        "evtRemun" => "S-1200",
        "evtPgtos" => "S-1210",
        "evtFechaEvPer" => "S-1299",
        _ => return Err(BAD),
    };
    let signature = children.next().ok_or(BAD)?;
    let id = evt.attribute("Id").ok_or(BAD)?;
    let company = evt
        .children()
        .find(|n| n.tag_name().name() == "ideEmpregador")
        .ok_or(BAD)?;
    let emp = value(company, "nrInsc").ok_or(BAD)?;
    if !root.has_tag_name((ns.as_str(), "eSocial"))
        || !evt.has_tag_name((ns.as_str(), kind))
        || !signature.has_tag_name((DS, "Signature"))
        || children.next().is_some()
        || !signature
            .descendants()
            .any(|n| n.has_tag_name((DS, "SignatureValue")) && n.text().is_some())
        || !id.starts_with("ID")
        || id.len() != 36
        || !digits(&id[2..])
        || value(evt, "perApur") != Some(month)
        || value(evt, "tpAmb") != Some(environment.to_string().as_str())
        || value(company, "tpInsc") != Some("1")
        || !(emp == employer || emp == &employer[..8])
    {
        return Err(BAD);
    }
    let tp = if transmitter.len() == 14 { 1 } else { 2 };
    let xml = &text[root.range()];
    let body = format!(
        r#"<eSocial xmlns="http://www.esocial.gov.br/schema/lote/eventos/envio/v1_1_1"><envioLoteEventos grupo="3"><ideEmpregador><tpInsc>1</tpInsc><nrInsc>{emp}</nrInsc></ideEmpregador><ideTransmissor><tpInsc>{tp}</tpInsc><nrInsc>{transmitter}</nrInsc></ideTransmissor><eventos><evento Id="{id}">{xml}</evento></eventos></envioLoteEventos></eSocial>"#
    );
    Ok((id.to_owned(), code.into(), body))
}
struct Response {
    status: &'static str,
    message: String,
    protocol: Option<String>,
    receipt: Option<String>,
}
fn parse(text: &str, query: bool) -> Result<Response, Error> {
    let doc = Document::parse(text).map_err(|_| UNCERTAIN)?;
    let root = doc.root_element();
    let code = value(root, "cdResposta").ok_or(UNCERTAIN)?;
    let protocol = value(root, "protocoloEnvio")
        .filter(|s| {
            s.len() <= 80 && !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit() || b == b'.')
        })
        .map(str::to_string);
    let receipt = value(root, "nrRecibo")
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let status = match code {
        "201" | "202" if query && receipt.is_some() => "accepted",
        "201" | "202" | "203" if !query && protocol.is_some() => "processing",
        "101" if query => "processing",
        "201" | "202" if query && value(root, "codigo").is_some() => "rejected",
        "401" | "402" | "403" | "404" | "405" => "rejected",
        "406" | "407" if !query => "rejected",
        _ => return Err(UNCERTAIN),
    };
    let message = format!(
        "{code} · {}",
        value(root, "descResposta")
            .unwrap_or("Consulte o protocolo")
            .chars()
            .take(180)
            .collect::<String>()
    );
    Ok(Response {
        status,
        message,
        protocol,
        receipt,
    })
}
async fn finish(
    pool: &PgPool,
    id: i32,
    result: Result<Response, Error>,
    query: bool,
) -> Result<StatusCode, Error> {
    if query && result.is_err() {
        return Err(UNCERTAIN);
    }
    let response = result.unwrap_or(Response {
        status: "unknown",
        message: UNCERTAIN.1.into(),
        protocol: None,
        receipt: None,
    });
    sqlx::query("UPDATE esocial_batches SET status=$2,message=$3,protocol=coalesce(protocol,$4),receipts=$5 WHERE id=$1 AND status IN ('sending','processing')")
        .bind(id).bind(response.status).bind(response.message).bind(response.protocol).bind(response.receipt)
        .execute(pool).await.map_err(db)?;
    Ok(StatusCode::NO_CONTENT)
}
#[derive(Deserialize)]
pub struct Submission {
    revision: i32,
    xml: String,
    confirm: String,
}
pub async fn submit(
    State(pool): State<PgPool>,
    Extension(user): Extension<CurrentUser>,
    Path(key): Path<String>,
    Json(input): Json<Submission>,
) -> Result<StatusCode, Error> {
    let service = Service::load()?;
    let expected = if service.env == 2 {
        "TESTAR"
    } else {
        "TRANSMITIR"
    };
    if input.confirm != expected {
        return Err((INVALID, "Confirme o ambiente de envio."));
    }
    let month = period(&key)?;
    let (mut tx, data) = lock(&pool, month, input.revision).await?;
    let closure = data.closed.ok_or(STALE)?;
    let employer: String = closure
        .document
        .chars()
        .filter(char::is_ascii_digit)
        .collect();
    let (event_id, code, body) = event(
        &input.xml,
        &key,
        service.env,
        &employer,
        &service.transmitter,
    )?;
    let digest = hex::encode(Sha256::digest(format!("{}:{event_id}", service.env)));
    let id:i32=sqlx::query_scalar("INSERT INTO esocial_batches(period,actor,environment,employer,transmitter,digest,event_ids)
        VALUES($1,$2,$3,$4,$5,$6,$7) ON CONFLICT DO NOTHING RETURNING id")
        .bind(month).bind(user.id).bind(service.env).bind(&employer).bind(&service.transmitter)
        .bind(digest).bind(vec![event_id]).fetch_optional(&mut *tx).await.map_err(db)?
        .ok_or((StatusCode::CONFLICT,"Evento já enviado ou reservado. Confira o protocolo."))?;
    history(
        &mut tx,
        month,
        user.id,
        &format!("Envio eSocial {code} · lote #{id}"),
        None,
    )
    .await?;
    tx.commit().await.map_err(db)?;
    finish(&pool, id, service.send(false, body).await, false).await
}
pub async fn check(
    State(pool): State<PgPool>,
    Path((key, id)): Path<(String, i32)>,
) -> Result<StatusCode, Error> {
    let service = Service::load()?;
    let protocol:String=sqlx::query_scalar("SELECT protocol FROM esocial_batches WHERE period=$1 AND id=$2 AND environment=$3 AND transmitter=$4 AND protocol IS NOT NULL AND status='processing'")
        .bind(period(&key)?).bind(id).bind(service.env).bind(&service.transmitter).fetch_optional(&pool).await.map_err(db)?.ok_or(STALE)?;
    let body = format!(
        r#"<eSocial xmlns="http://www.esocial.gov.br/schema/lote/eventos/envio/consulta/retornoProcessamento/v1_0_0"><consultaLoteEventos><protocoloEnvio>{protocol}</protocoloEnvio></consultaLoteEventos></eSocial>"#
    );
    finish(&pool, id, service.send(true, body).await, true).await
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn signed_event_envelope_is_bound_to_company_month_and_environment() {
        let id = format!("ID{:034}", 1);
        let xml = format!(
            r#"<eSocial xmlns="http://www.esocial.gov.br/schema/evt/evtRemun/v_S_01_03_00"><evtRemun Id="{id}"><ideEvento><perApur>2026-02</perApur><tpAmb>2</tpAmb></ideEvento><ideEmpregador><tpInsc>1</tpInsc><nrInsc>11223344</nrInsc></ideEmpregador></evtRemun><Signature xmlns="{DS}"><SignatureValue>test</SignatureValue></Signature></eSocial>"#
        );
        let build =
            |s: &str, m: &str, env: i16, company: &str| event(s, m, env, company, "11223344000100");
        let (_, code, body) = build(&xml, "2026-02", 2, "11223344000100").unwrap();
        assert_eq!(code, "S-1200");
        assert!(body.contains(&xml));
        assert!(build(&xml, "2026-01", 2, "11223344000100").is_err());
        assert!(build(&xml, "2026-02", 1, "11223344000100").is_err());
        assert!(build(&xml, "2026-02", 2, "11223345000100").is_err());
        assert!(
            build(
                &xml.replace("SignatureValue", "Missing"),
                "2026-02",
                2,
                "11223344000100"
            )
            .is_err()
        );
    }
    #[test]
    fn receipt_is_distinct_from_protocol() {
        let response =
            "<retorno><cdResposta>201</cdResposta><protocoloEnvio>1.2.3</protocoloEnvio></retorno>";
        assert_eq!(parse(response, false).unwrap().status, "processing");
        assert!(parse(response, true).is_err());
        let receipt = "<retorno><cdResposta>201</cdResposta><nrRecibo>9.87</nrRecibo></retorno>";
        assert_eq!(parse(receipt, true).unwrap().status, "accepted");
        assert!(parse("<html/>", true).is_err());
    }
}
