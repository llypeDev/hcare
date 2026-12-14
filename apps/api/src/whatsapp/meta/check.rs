//! Read-only diagnostics for attendance alerts. Never starts the server or opens the DB.
use super::{Provider, client, phone, setting, wppconnect::Gateway};
use serde_json::Value;

const REQUIRED: &[&str] = &[
    "WHATSAPP_GRAPH_VERSION",
    "WHATSAPP_PHONE_NUMBER_ID",
    "WHATSAPP_ACCESS_TOKEN",
    "WHATSAPP_APP_SECRET",
    "WHATSAPP_VERIFY_TOKEN",
    "WHATSAPP_ALERT_PHONE",
    "WHATSAPP_ALERT_TEMPLATE",
];

const SIDECAR: &[&str] = &[
    "WPPCONNECT_URL",
    "WPPCONNECT_SECRET_KEY",
    "WPPCONNECT_WEBHOOK_TOKEN",
    "WHATSAPP_ALERT_PHONE",
];

/// The unofficial provider only has settings and a paired session to check.
async fn run_sidecar(online: bool) -> Result<(), &'static str> {
    let mut ok = true;
    println!("Configuração do WhatsApp pelo wppconnect-server");
    for &key in SIDECAR {
        if setting(key).is_ok() {
            println!("OK        {key}");
        } else {
            ok = false;
            println!("PENDENTE  {key} ausente ou inválido");
        }
    }
    let gateway = Gateway::configured().ok().filter(|_| ok);
    let Some(gateway) = gateway else {
        return Err("Revise as variáveis pendentes. Nenhuma consulta externa foi feita.");
    };
    if !online {
        println!("Formato local conferido. Use --online para consultar a sessão sem enviar mensagens.");
        return Ok(());
    }
    let client = client().map_err(|(_, message)| message)?;
    let state = gateway.get(&client, "status-session").await;
    let state = state.ok_or("O wppconnect-server não respondeu. Confira WPPCONNECT_URL e WPPCONNECT_SECRET_KEY.")?;
    if state["status"] != "CONNECTED" {
        println!("PENDENTE  Sessão do WhatsApp — pareie o número em Ponto → Alertas");
        return Err("A sessão ainda não está conectada. Nenhuma mensagem foi enviada.");
    }
    println!("OK        Sessão do WhatsApp conectada");
    println!("Leitura concluída. Confira também o WEBHOOK_URL do wppconnect-server. Nenhuma mensagem enviada.");
    Ok(())
}

pub async fn run(args: &[String]) -> Result<(), &'static str> {
    let online = match args {
        [] => false,
        [flag] if flag == "--meta" || flag == "--online" => true,
        _ => return Err("Uso: homecare-api check-whatsapp [--online]"),
    };
    match Provider::configured() {
        Ok(Provider::Meta) => (),
        Ok(Provider::Wppconnect) => return run_sidecar(online).await,
        Err(_) => return Err("WHATSAPP_PROVIDER deve ser meta ou wppconnect."),
    }
    let mut ok = true;
    let ids = ["WHATSAPP_BUSINESS_ACCOUNT_ID", "WHATSAPP_APP_ID"];
    println!("Configuração dos alertas de ponto");
    for &key in REQUIRED.iter().chain(ids.iter().filter(|_| online)) {
        if setting(key).is_ok() {
            println!("OK        {key}");
        } else {
            ok = false;
            println!("PENDENTE  {key} ausente ou inválido");
        }
    }
    if !ok {
        return Err("Revise as variáveis pendentes. Nenhuma consulta externa foi feita.");
    }
    if !online {
        println!(
            "Formato local conferido. Use --online para consultar a conta sem enviar mensagens."
        );
        return Ok(());
    }
    let value = |key| setting(key).map_err(|_| "Configuração alterada durante a verificação.");
    let api = Graph {
        client: client().map_err(|(_, message)| message)?,
        base: format!(
            "https://graph.facebook.com/{}/{}",
            value("WHATSAPP_GRAPH_VERSION")?,
            value("WHATSAPP_BUSINESS_ACCOUNT_ID")?
        ),
        token: value("WHATSAPP_ACCESS_TOKEN")?,
    };
    let sender = value("WHATSAPP_PHONE_NUMBER_ID")?;
    let recipient = phone(&value("WHATSAPP_ALERT_PHONE")?).ok_or("Destino inválido.")?;
    let app = value("WHATSAPP_APP_ID")?;
    let template = value("WHATSAPP_ALERT_TEMPLATE")?;
    let results = [
        ("Número remetente", api.sender(&sender, &recipient).await),
        (
            "Assinatura do aplicativo na conta",
            api.subscription(&app).await,
        ),
        ("Modelo de alerta em pt_BR", api.template(&template).await),
    ];
    for (label, result) in results {
        match result {
            Ok(()) => println!("OK        {label}"),
            Err(reason) => {
                println!("PENDENTE  {label} — {reason}");
                ok = false;
            }
        }
    }
    if !ok {
        return Err("Há pendências na conta. Nenhuma mensagem foi enviada.");
    }
    println!(
        "Leitura concluída. Confira o webhook, o campo messages e a permissão de envio no painel da Meta. Nenhuma mensagem enviada."
    );
    Ok(())
}

struct Graph {
    client: reqwest::Client,
    base: String,
    token: String,
}

type ResultCheck = Result<(), &'static str>;

impl Graph {
    async fn find(
        &self,
        edge: &str,
        params: &[(&str, &str)],
        matches: impl Fn(&Value) -> bool,
    ) -> Result<Option<Value>, &'static str> {
        let mut after = None::<String>;
        for _ in 0..10 {
            let mut req = self
                .client
                .get(format!("{}/{edge}", self.base))
                .bearer_auth(&self.token)
                .query(params)
                .query(&[("limit", "100")]);
            if let Some(cursor) = &after {
                req = req.query(&[("after", cursor)]);
            }
            let response = req
                .send()
                .await
                .map_err(|_| "falha de conexão com a Meta")?;
            if !response.status().is_success() {
                // Graph errors and paging URLs can contain credentials or personal data.
                return Err(match response.status().as_u16() {
                    401 | 403 => {
                        "verifique o token, o acesso à conta e whatsapp_business_management"
                    }
                    429 => "limite de consultas da Meta atingido",
                    400 => "confira os IDs, a versão, o token e as permissões na Meta",
                    _ => "a Meta não concluiu a consulta",
                });
            }
            let page = response
                .json::<Value>()
                .await
                .map_err(|_| "resposta inválida da Meta")?;
            let data = page["data"]
                .as_array()
                .ok_or("lista ausente na resposta da Meta")?;
            if let Some(item) = data.iter().find(|v| matches(v)) {
                return Ok(Some(item.clone()));
            }
            if page
                .pointer("/paging/next")
                .and_then(Value::as_str)
                .is_none()
            {
                return Ok(None);
            }
            // Rebuild every request against the same host. Never follow paging.next.
            let cursor = page
                .pointer("/paging/cursors/after")
                .and_then(Value::as_str)
                .ok_or("paginação incompleta")?;
            after = Some(cursor.to_owned());
        }
        Err("limite de páginas do diagnóstico atingido")
    }

    async fn sender(&self, id: &str, recipient: &str) -> ResultCheck {
        let number = self
            .find(
                "phone_numbers",
                &[("fields", "id,display_phone_number,status")],
                |n| n["id"] == id,
            )
            .await?
            .ok_or("número não encontrado nesta conta")?;
        if number["status"] != "CONNECTED" {
            return Err("o remetente ainda não está conectado");
        }
        let display = number["display_phone_number"]
            .as_str()
            .ok_or("remetente sem telefone")?;
        let digits: String = display.chars().filter(char::is_ascii_digit).collect();
        if digits.is_empty() || digits == recipient {
            return Err("confira se o destino é diferente do remetente");
        }
        Ok(())
    }

    async fn subscription(&self, app: &str) -> ResultCheck {
        self.find("subscribed_apps", &[], |v| {
            v["whatsapp_business_api_data"]["id"] == app
        })
        .await?
        .ok_or("vincule o aplicativo à conta do WhatsApp Business")?;
        Ok(())
    }

    async fn template(&self, name: &str) -> ResultCheck {
        let model = self
            .find(
                "message_templates",
                &[
                    ("name", name),
                    ("fields", "name,language,status,components"),
                ],
                |v| v["name"] == name && v["language"] == "pt_BR",
            )
            .await?
            .ok_or("modelo não encontrado em português do Brasil")?;
        check_template(&model)
    }
}

fn check_template(model: &Value) -> ResultCheck {
    if model["status"] != "APPROVED" {
        return Err("modelo sem aprovação ativa");
    }
    let parts = model["components"]
        .as_array()
        .ok_or("modelo sem componentes")?;
    let [body] = parts.as_slice() else {
        return Err("use apenas o corpo de texto, sem botões, cabeçalho ou rodapé");
    };
    let text = body["text"].as_str().unwrap_or_default();
    let mut slots = text
        .split("{{")
        .skip(1)
        .map(|s| s.split_once("}}").map(|p| p.0));
    if body["type"] != "BODY" || !slots.by_ref().eq([Some("1"), Some("2"), Some("3")]) {
        return Err("o texto deve ter as variáveis posicionais 1, 2 e 3, nessa ordem");
    }
    Ok(())
}

#[cfg(test)]
mod tests;
