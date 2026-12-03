//! Logging con `tracing` y redacción de secretos.
//!
//! Regla: nunca registrar audio, transcripciones, documentos ni credenciales.
//! `redact` es una red de seguridad para textos de terceros (errores, respuestas).

use std::fs::{self, File, OpenOptions};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use tracing_subscriber::EnvFilter;
use tracing_subscriber::fmt;
use tracing_subscriber::prelude::*;

/// Nombre del archivo de registro dentro de la carpeta de logs de la app.
pub const LOG_FILE: &str = "meeting-copilot.log";
/// Al arrancar, un registro mayor que esto pasa a `.old` (se conserva una sola copia).
pub const MAX_LOG_BYTES: u64 = 5 * 1024 * 1024;

/// Carpeta de logs: la misma que `app_log_dir` de Tauri en Windows
/// (`%LOCALAPPDATA%<identificador>logs`), que borra el desinstalador si se le pide.
pub fn log_dir(identifier: &str) -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join(identifier).join("logs"))
}

/// Abre el archivo de registro, rotándolo si es demasiado grande.
pub fn open_log_file(dir: &Path) -> std::io::Result<File> {
    fs::create_dir_all(dir)?;
    let path = dir.join(LOG_FILE);
    if fs::metadata(&path).is_ok_and(|m| m.len() > MAX_LOG_BYTES) {
        fs::rename(&path, dir.join(format!("{LOG_FILE}.old")))?;
    }
    OpenOptions::new().create(true).append(true).open(path)
}

/// Inicializa el logging a stderr y, si se puede, a archivo (la app instalada no tiene consola).
/// Nivel por defecto `info`; se puede cambiar con `RUST_LOG`. Solo se registran métricas y
/// eventos: nunca audio, transcripciones, preguntas, respuestas, documentos ni claves.
pub fn init(dir: Option<&Path>) -> Option<PathBuf> {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    let file = dir.and_then(|d| open_log_file(d).ok());
    let path = file.as_ref().and(dir).map(|d| d.join(LOG_FILE));
    let file_layer = file.map(|f| {
        fmt::layer()
            .with_ansi(false)
            .with_target(false)
            .with_writer(Mutex::new(f))
    });
    let _ = tracing_subscriber::registry()
        .with(filter)
        .with(fmt::layer().with_target(false))
        .with(file_layer)
        .try_init();
    path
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
    fn rotates_large_log_files() {
        let dir = std::env::temp_dir().join(format!("mc-logs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(super::LOG_FILE);
        std::fs::write(&path, vec![b'x'; super::MAX_LOG_BYTES as usize + 1]).unwrap();
        let f = super::open_log_file(&dir).unwrap();
        assert_eq!(f.metadata().unwrap().len(), 0, "archivo nuevo tras rotar");
        assert!(dir.join(format!("{}.old", super::LOG_FILE)).exists());
        drop(f);
        // Un archivo pequeño se conserva y se sigue escribiendo al final.
        std::fs::write(&path, b"abc").unwrap();
        assert_eq!(
            super::open_log_file(&dir)
                .unwrap()
                .metadata()
                .unwrap()
                .len(),
            3
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn leaves_other_text() {
        assert_eq!(redact("sin secretos"), "sin secretos");
        assert_eq!(redact(""), "");
    }
}
