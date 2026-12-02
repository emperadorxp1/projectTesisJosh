//! Credenciales en el Administrador de credenciales de Windows (crate `keyring`).
//! La clave nunca se imprime, se registra en logs ni se escribe en archivos del proyecto.

use anyhow::{Context, Result};

const SERVICE: &str = "meeting-copilot";
const OPENAI_USER: &str = "openai-api-key";

fn entry() -> Result<keyring::Entry> {
    keyring::Entry::new(SERVICE, OPENAI_USER)
        .context("no se pudo abrir el almacén de credenciales del sistema")
}

pub fn set_openai_key(key: &str) -> Result<()> {
    entry()?
        .set_password(key)
        .context("no se pudo guardar la clave")
}

/// Devuelve la clave, `None` si no hay ninguna guardada.
pub fn get_openai_key() -> Result<Option<String>> {
    match entry()?.get_password() {
        Ok(k) => Ok(Some(k)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(e).context("no se pudo leer la clave"),
    }
}

pub fn delete_openai_key() -> Result<bool> {
    match entry()?.delete_credential() {
        Ok(()) => Ok(true),
        Err(keyring::Error::NoEntry) => Ok(false),
        Err(e) => Err(e).context("no se pudo borrar la clave"),
    }
}

/// Comprobación mínima de formato, sin revelar el contenido.
pub fn looks_like_openai_key(key: &str) -> bool {
    key.starts_with("sk-") && key.len() > 20 && !key.chars().any(char::is_whitespace)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_format_check() {
        assert!(looks_like_openai_key("sk-proj-abcdefghijklmnopqrstuvwxyz"));
        assert!(!looks_like_openai_key("abc"));
        assert!(!looks_like_openai_key("sk-short"));
        assert!(!looks_like_openai_key(
            "sk-proj-abcdefghijklm nopqrstuvwxyz"
        ));
    }
}
