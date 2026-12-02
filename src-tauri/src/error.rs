//! Errores estructurados que cruzan el IPC hacia el frontend.
//!
//! Se serializan como `{ "code": "...", "message": "..." }`. Los mensajes nunca contienen
//! secretos: los errores de terceros pasan por `logging::redact`.

use serde::Serialize;

use crate::logging::redact;

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("{0}")]
    Validation(String),
    #[error("error de almacenamiento: {0}")]
    Storage(String),
    #[error("error del almacén de credenciales: {0}")]
    Secrets(String),
    #[error("{0}")]
    Conflict(String),
    #[error("error interno: {0}")]
    Internal(String),
}

impl AppError {
    pub fn code(&self) -> &'static str {
        match self {
            AppError::Validation(_) => "validation",
            AppError::Storage(_) => "storage",
            AppError::Secrets(_) => "secrets",
            AppError::Conflict(_) => "conflict",
            AppError::Internal(_) => "internal",
        }
    }
}

impl Serialize for AppError {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct;
        let mut s = serializer.serialize_struct("AppError", 2)?;
        s.serialize_field("code", self.code())?;
        s.serialize_field("message", &redact(&self.to_string()))?;
        s.end()
    }
}

impl From<sqlx::Error> for AppError {
    fn from(e: sqlx::Error) -> Self {
        AppError::Storage(e.to_string())
    }
}

impl From<sqlx::migrate::MigrateError> for AppError {
    fn from(e: sqlx::migrate::MigrateError) -> Self {
        AppError::Storage(e.to_string())
    }
}

pub type AppResult<T> = Result<T, AppError>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serializes_code_and_message() {
        let json =
            serde_json::to_value(AppError::Validation("idioma no soportado".into())).unwrap();
        assert_eq!(
            json,
            serde_json::json!({ "code": "validation", "message": "idioma no soportado" })
        );
    }

    #[test]
    fn serialized_message_is_redacted() {
        let e = AppError::Internal("falló con sk-proj-abcdefghijklmnop".into());
        let json = serde_json::to_string(&e).unwrap();
        assert!(!json.contains("abcdefghijklmnop"), "{json}");
    }
}
