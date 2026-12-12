pub mod billing;
pub mod integration;
pub mod stock;

use axum::http::StatusCode;

type Error = (StatusCode, &'static str);
const INVALID: StatusCode = StatusCode::UNPROCESSABLE_ENTITY;

fn db(error: sqlx::Error) -> Error {
    if let Some(reason) = error.as_database_error() {
        if reason.is_foreign_key_violation() {
            return (INVALID, "Cadastro inexistente. Atualize os dados.");
        }
        if reason.is_unique_violation() {
            return (
                StatusCode::CONFLICT,
                "Registro já existente. Atualize os dados.",
            );
        }
    }
    // Avoid printing database detail fields containing payer names or notes.
    eprintln!(
        "Falha no registro administrativo ({:?})",
        error.as_database_error().and_then(|e| e.code())
    );
    (
        StatusCode::SERVICE_UNAVAILABLE,
        "Não foi possível concluir a operação.",
    )
}

fn text(input: &str, limit: usize) -> Result<&str, Error> {
    let input = input.trim();
    if input.is_empty() || input.chars().count() > limit || input.chars().any(char::is_control) {
        return Err((
            INVALID,
            "Confira o preenchimento e o tamanho dos campos de texto.",
        ));
    }
    Ok(input)
}
