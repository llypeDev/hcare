use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};

pub const SECRET: &[&str] = &[
    "WHATSAPP_ACCESS_TOKEN",
    "WHATSAPP_APP_SECRET",
    "WHATSAPP_VERIFY_TOKEN",
    "WPPCONNECT_SECRET_KEY",
    "WPPCONNECT_WEBHOOK_TOKEN",
    "ASAAS_API_KEY",
    "ASAAS_WEBHOOK_TOKEN",
    "ESOCIAL_CERT",
];

fn schema(kind: &str) -> &'static [(&'static str, &'static str)] {
    match kind {
        "whatsapp" => &[
            ("WHATSAPP_PROVIDER", "meta"),
            ("WHATSAPP_GRAPH_VERSION", "v27.0"),
            ("WHATSAPP_PHONE_NUMBER_ID", ""),
            ("WHATSAPP_ACCESS_TOKEN", ""),
            ("WHATSAPP_APP_SECRET", ""),
            ("WHATSAPP_VERIFY_TOKEN", ""),
            ("WHATSAPP_TEMPLATE", "confirmacao_plantao"),
            ("WHATSAPP_ALERT_PHONE", ""),
            ("WHATSAPP_ALERT_TEMPLATE", "alerta_ponto"),
            ("WHATSAPP_BUSINESS_ACCOUNT_ID", ""),
            ("WHATSAPP_APP_ID", ""),
            ("WPPCONNECT_URL", "http://127.0.0.1:21465"),
            ("WPPCONNECT_SESSION", "homecare"),
            ("WPPCONNECT_SECRET_KEY", ""),
            ("WPPCONNECT_WEBHOOK_TOKEN", ""),
        ],
        "asaas" => &[
            ("ASAAS_ENVIRONMENT", "sandbox"),
            ("ASAAS_API_KEY", ""),
            ("ASAAS_WEBHOOK_TOKEN", ""),
            ("ASAAS_NFSE_TAXES", ""),
        ],
        "esocial" => &[
            ("ESOCIAL_AMBIENTE", "restrita"),
            ("ESOCIAL_TRANSMISSOR", ""),
        ],
        _ => &[
            ("MAP_ENABLED", "true"),
            ("CEP_ENABLED", "true"),
            ("SEARCH_ENABLED", "true"),
            ("MAP_ZOOM", "13"),
        ],
    }
}
// Form suggestions become active only after an explicit save. A partially
// configured server must stay inactive, even when the form suggests an environment.
pub fn suggest(kind: &str, f: &mut Fields) {
    for &(name, default) in schema(kind) {
        if !default.is_empty() {
            f.entry(name.to_owned())
                .or_insert_with(|| default.to_owned());
        }
    }
}
pub fn defaults(kind: &str) -> Fields {
    let mut f = Fields::new();
    for &(name, default) in schema(kind) {
        let value = if kind == "places" {
            None
        } else {
            env::var(name).ok().filter(|s| !s.is_empty())
        };
        let fallback =
            if kind == "places" || matches!(name, "WHATSAPP_PROVIDER" | "WPPCONNECT_SESSION") {
                default
            } else {
                ""
            };
        let v = value.as_deref().unwrap_or(fallback);
        if !v.is_empty() {
            f.insert(name.into(), v.into());
        }
    }
    if kind == "esocial"
        && let Some(path) = env::var_os("ESOCIAL_CERT_PEM")
        && let Ok(pem) = std::fs::read_to_string(path)
    {
        f.insert("ESOCIAL_CERT".into(), pem);
    }
    f
}

pub(super) fn trusted_url(url: &str) -> bool {
    let url = url.trim_end_matches('/');
    let Ok(u) = reqwest::Url::parse(url) else {
        return false;
    };
    if !matches!(u.scheme(), "http" | "https")
        || u.password().is_some()
        || !u.username().is_empty()
        || u.query().is_some()
        || u.fragment().is_some()
    {
        return false;
    }
    matches!(
        url,
        "http://127.0.0.1:21465"
            | "http://wppconnect:21465"
            | "http://wppconnect-server:21465"
            | "http://localhost:21465"
    ) || env::var("WPPCONNECT_URL").is_ok_and(|s| s.trim_end_matches('/') == url)
        || env::var("WPPCONNECT_ALLOWED_URLS")
            .is_ok_and(|s| s.split(',').any(|v| v.trim().trim_end_matches('/') == url))
}
pub fn patch(kind: &str, f: &mut Fields, values: Fields) -> Result<(), Error> {
    if let Some(new) = values.get("WPPCONNECT_URL")
        && Some(new) != f.get("WPPCONNECT_URL")
        && f.contains_key("WPPCONNECT_SECRET_KEY")
        && !values.contains_key("WPPCONNECT_SECRET_KEY")
    {
        return Err((
            INVALID,
            "Ao mudar o servidor WPPConnect, informe a chave da nova conexão.",
        ));
    }
    for (k, v) in values {
        if !schema(kind).iter().any(|&(n, _)| k == n)
            || v.len() > 8192
            || v.trim() != v
            || v.chars().any(char::is_control)
        {
            return Err(BAD);
        }
        if v.is_empty() {
            f.remove(&k);
        } else {
            f.insert(k, v);
        }
    }
    Ok(())
}
pub fn production(f: &Fields) -> bool {
    f.get("ESOCIAL_AMBIENTE").is_some_and(|v| v == "producao")
        || f.get("ASAAS_ENVIRONMENT")
            .is_some_and(|v| v == "production")
}
pub fn validate(kind: &str, f: &Fields, managed: bool) -> Result<(), Error> {
    let get = |name: &str| f.get(name).map(String::as_str).unwrap_or("");
    match kind {
        "whatsapp" => {
            let required: &[&str] = match get("WHATSAPP_PROVIDER") {
                "meta" => &[
                    "WHATSAPP_GRAPH_VERSION",
                    "WHATSAPP_PHONE_NUMBER_ID",
                    "WHATSAPP_ACCESS_TOKEN",
                    "WHATSAPP_TEMPLATE",
                    "WHATSAPP_APP_SECRET",
                    "WHATSAPP_VERIFY_TOKEN",
                ],
                "wppconnect" => &[
                    "WPPCONNECT_URL",
                    "WPPCONNECT_SECRET_KEY",
                    "WPPCONNECT_WEBHOOK_TOKEN",
                    "WPPCONNECT_SESSION",
                ],
                _ => return Err(BAD),
            };
            if required.iter().any(|k| get(k).is_empty()) {
                return Err((
                    INVALID,
                    "Preencha as credenciais e os dados do provedor escolhido.",
                ));
            }
            if f.iter().any(|(k, v)| !whatsapp::valid_setting(k, v)) {
                return Err((
                    INVALID,
                    "Confira os IDs numéricos, o telefone com + e DDI, os modelos e os tokens do WhatsApp.",
                ));
            }
            if managed && !get("WPPCONNECT_URL").is_empty() && !trusted_url(get("WPPCONNECT_URL")) {
                return Err((
                    INVALID,
                    "Use o WPPConnect local ou uma URL autorizada em WPPCONNECT_ALLOWED_URLS.",
                ));
            }
        }
        "asaas" => {
            let prefix = match get("ASAAS_ENVIRONMENT") {
                "sandbox" => "$aact_hmlg_",
                "production" if managed => "$aact_prod_",
                _ => return Err(BAD),
            };
            let key = get("ASAAS_API_KEY");
            if !key.starts_with(prefix)
                || key.len() == prefix.len()
                || !key.bytes().all(|c| c.is_ascii_graphic())
            {
                return Err((
                    INVALID,
                    "A chave do Asaas precisa corresponder ao ambiente escolhido.",
                ));
            }
            let token = get("ASAAS_WEBHOOK_TOKEN");
            if key == token
                || !(32..=255).contains(&token.len())
                || !token.bytes().all(|b| b.is_ascii_graphic())
            {
                return Err((
                    INVALID,
                    "Use um token de webhook diferente da chave, com 32 a 255 caracteres sem espaços.",
                ));
            }
            if let Some(t) = f.get("ASAAS_NFSE_TAXES")
                && integration::parse_taxes(t).is_none()
            {
                return Err((
                    INVALID,
                    "Confira as seis alíquotas de 0 a 100 e a retenção de ISS.",
                ));
            }
        }
        "esocial" => {
            let id = get("ESOCIAL_TRANSMISSOR");
            if !matches!(get("ESOCIAL_AMBIENTE"), "producao" | "restrita")
                || !matches!(id.len(), 11 | 14)
                || !id.bytes().all(|b| b.is_ascii_digit())
            {
                return Err((
                    INVALID,
                    "Confira o ambiente e o CPF ou CNPJ do transmissor.",
                ));
            }
            if !f.contains_key("ESOCIAL_CERT") {
                return Err(CERT_ERROR);
            }
        }
        "places" => {
            if ["MAP_ENABLED", "CEP_ENABLED", "SEARCH_ENABLED"]
                .iter()
                .any(|k| !matches!(get(k), "true" | "false"))
                || !matches!(get("MAP_ZOOM").parse::<u8>(), Ok(2..=19))
            {
                return Err(BAD);
            }
        }
        _ => return Err(BAD),
    }
    Ok(())
}

const CERT_ERROR: Error = (
    INVALID,
    "Confira a senha e o arquivo A1 (.pfx ou .p12) ou o PEM com chave privada.",
);
pub fn certificate(data: &str, password: &str) -> Result<String, Error> {
    let bytes = STANDARD.decode(data).map_err(|_| CERT_ERROR)?;
    let pem = if bytes.starts_with(b"-----BEGIN") {
        String::from_utf8(bytes).map_err(|_| CERT_ERROR)?
    } else {
        let ks = p12_keystore::KeyStore::from_pkcs12(&bytes, password, Default::default())
            .map_err(|_| CERT_ERROR)?;
        let (_, chain) = ks.private_key_chain().ok_or(CERT_ERROR)?;
        let mut out = String::new();
        let mut add = |label: &str, der: &[u8]| {
            out.push_str(&format!("-----BEGIN {label}-----\n"));
            for line in STANDARD.encode(der).as_bytes().chunks(64) {
                out.push_str(&String::from_utf8_lossy(line));
                out.push('\n');
            }
            out.push_str(&format!("-----END {label}-----\n"));
        };
        add("PRIVATE KEY", chain.key().as_der());
        for certificate in chain.certs() {
            add("CERTIFICATE", certificate.as_der())
        }
        out
    };
    let identity = reqwest::Identity::from_pem(pem.as_bytes()).map_err(|_| CERT_ERROR)?;
    reqwest::Client::builder()
        .identity(identity)
        .build()
        .map_err(|_| CERT_ERROR)?;
    Ok(pem)
}

pub async fn probe_places() -> Result<&'static str, Error> {
    let client = reqwest::Client::builder()
        .user_agent("Homecare/1.0 (diagnostico de conectividade)")
        .timeout(std::time::Duration::from_secs(5))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|_| BAD)?;
    let mut any = false;
    for (key, url, err) in [
        (
            "MAP_ENABLED",
            "https://tile.openstreetmap.org/0/0/0.png",
            "OpenStreetMap indisponível.",
        ),
        (
            "CEP_ENABLED",
            "https://viacep.com.br/ws/01001000/json/",
            "ViaCEP indisponível.",
        ),
        (
            "SEARCH_ENABLED",
            "https://nominatim.openstreetmap.org/status.php",
            "Nominatim indisponível.",
        ),
    ] {
        if setting(key).as_deref() != Ok("true") {
            continue;
        }
        any = true;
        if !client
            .get(url)
            .send()
            .await
            .is_ok_and(|r| r.status().is_success())
        {
            return Err((StatusCode::BAD_GATEWAY, err));
        }
    }
    if !any {
        return Err((INVALID, "Nenhum serviço de localização habilitado."));
    }
    Ok("Os serviços de localização habilitados responderam ao servidor.")
}
