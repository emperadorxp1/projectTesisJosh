//! Logging con `tracing` y redacción de secretos.
//!
//! Regla: nunca registrar audio, transcripciones, documentos ni credenciales.
//! `redact` es una red de seguridad para textos de terceros (errores, respuestas).

use tracing_subscriber::EnvFilter;

/// Inicializa el logging a stderr. Nivel por defecto `info`; se puede cambiar con `RUST_LOG`.
pub fn init() {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_target(false)
        .try_init();
}

/// Sustituye cualquier token con forma de clave de API (`sk-…`) por `sk-***`.
pub fn redact(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(pos) = rest.find("sk-") {
        out.push_str(&rest[..pos]);
        let token_len = rest[pos..]
            .find(|c: char| {
                c.is_whitespace() || matches!(c, '"' | '\'' | ',' | ';' | ')' | ']' | '}')
            })
            .unwrap_or(rest.len() - pos);
        out.push_str("sk-***");
        rest = &rest[pos + token_len..];
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::redact;

    #[test]
    fn redacts_keys() {
        assert_eq!(
            redact("clave sk-proj-AbC123 inválida"),
            "clave sk-*** inválida"
        );
        assert_eq!(redact(r#"{"key":"sk-abc"}"#), r#"{"key":"sk-***"}"#);
        assert_eq!(redact("a sk-1, b sk-2"), "a sk-***, b sk-***");
    }

    #[test]
    fn leaves_other_text() {
        assert_eq!(redact("sin secretos"), "sin secretos");
        assert_eq!(redact(""), "");
    }
}
