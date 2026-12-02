//! Credenciales en el almacén del sistema (Administrador de credenciales de Windows) vía `keyring`.
//!
//! Mismo servicio/usuario que `spikes/audio-spike`, así que una clave guardada con
//! `cargo run -- key set` sirve también para la app.

use std::collections::HashMap;
use std::sync::Mutex;

use crate::domain::ports::{Provider, SecretStore};
use crate::error::{AppError, AppResult};

const SERVICE: &str = "meeting-copilot";

fn user(provider: Provider) -> String {
    format!("{}-api-key", provider.id())
}

pub struct KeyringSecretStore;

impl KeyringSecretStore {
    fn entry(provider: Provider) -> AppResult<keyring::Entry> {
        keyring::Entry::new(SERVICE, &user(provider)).map_err(|e| AppError::Secrets(e.to_string()))
    }
}

impl SecretStore for KeyringSecretStore {
    fn set(&self, provider: Provider, secret: &str) -> AppResult<()> {
        Self::entry(provider)?
            .set_password(secret)
            .map_err(|e| AppError::Secrets(e.to_string()))
    }

    fn get(&self, provider: Provider) -> AppResult<Option<String>> {
        match Self::entry(provider)?.get_password() {
            Ok(s) => Ok(Some(s)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(AppError::Secrets(e.to_string())),
        }
    }

    fn delete(&self, provider: Provider) -> AppResult<bool> {
        match Self::entry(provider)?.delete_credential() {
            Ok(()) => Ok(true),
            Err(keyring::Error::NoEntry) => Ok(false),
            Err(e) => Err(AppError::Secrets(e.to_string())),
        }
    }
}

/// Almacén en memoria para tests.
#[derive(Default)]
pub struct InMemorySecretStore {
    inner: Mutex<HashMap<&'static str, String>>,
}

impl SecretStore for InMemorySecretStore {
    fn set(&self, provider: Provider, secret: &str) -> AppResult<()> {
        self.inner
            .lock()
            .unwrap()
            .insert(provider.id(), secret.to_string());
        Ok(())
    }

    fn get(&self, provider: Provider) -> AppResult<Option<String>> {
        Ok(self.inner.lock().unwrap().get(provider.id()).cloned())
    }

    fn delete(&self, provider: Provider) -> AppResult<bool> {
        Ok(self.inner.lock().unwrap().remove(provider.id()).is_some())
    }
}

/// Valida el formato de una credencial antes de guardarla (sin revelar su contenido en errores).
pub fn validate_secret(provider: Provider, secret: &str) -> AppResult<()> {
    if secret.is_empty() || secret.len() > 512 || secret.chars().any(char::is_whitespace) {
        return Err(AppError::Validation(
            "la clave está vacía, es demasiado larga o contiene espacios".into(),
        ));
    }
    match provider {
        Provider::OpenAi if !secret.starts_with("sk-") || secret.len() < 20 => {
            Err(AppError::Validation(
                "no parece una API key de OpenAI (debe empezar por \"sk-\")".into(),
            ))
        }
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_openai_keys() {
        assert!(validate_secret(Provider::OpenAi, "sk-proj-abcdefghijklmnopqrst").is_ok());
        assert!(validate_secret(Provider::OpenAi, "").is_err());
        assert!(validate_secret(Provider::OpenAi, "sk-corta").is_err());
        assert!(validate_secret(Provider::OpenAi, "pk-abcdefghijklmnopqrstuvwxyz").is_err());
        assert!(validate_secret(Provider::OpenAi, "sk-abc defghijklmnopqrstuvwxyz").is_err());
    }

    #[test]
    fn validation_errors_never_include_the_secret() {
        let err = validate_secret(Provider::OpenAi, "pk-secreto-que-no-debe-salir").unwrap_err();
        assert!(!err.to_string().contains("secreto-que-no-debe-salir"));
    }

    #[test]
    fn in_memory_store_roundtrip() {
        let s = InMemorySecretStore::default();
        assert_eq!(s.get(Provider::OpenAi).unwrap(), None);
        s.set(Provider::OpenAi, "sk-x").unwrap();
        assert_eq!(s.get(Provider::OpenAi).unwrap().as_deref(), Some("sk-x"));
        assert!(s.delete(Provider::OpenAi).unwrap());
        assert!(!s.delete(Provider::OpenAi).unwrap());
    }
}
