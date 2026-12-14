//! `check-whatsapp`: read-only diagnostics. Never starts the server or opens the DB.
use super::{Provider, meta, wppconnect};

pub async fn run(args: &[String]) -> Result<(), &'static str> {
    let online = match args {
        [] => false,
        [flag] if flag == "--meta" || flag == "--online" => true,
        _ => return Err("Uso: homecare-api check-whatsapp [--online]"),
    };
    match Provider::configured() {
        Ok(Provider::Meta) => meta::check::run(online).await,
        Ok(Provider::Wppconnect) => wppconnect::check(online).await,
        Err(_) => Err("WHATSAPP_PROVIDER deve ser meta ou wppconnect."),
    }
}
