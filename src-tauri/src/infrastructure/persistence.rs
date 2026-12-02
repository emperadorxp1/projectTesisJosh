//! Persistencia local en SQLite (`sqlx`), con migraciones versionadas en `src-tauri/migrations`.
//! Por defecto solo se guardan ajustes y guiones; nunca audio ni credenciales (D-003).

use std::path::Path;
use std::str::FromStr;

use sqlx::Row;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePool, SqlitePoolOptions};

use crate::domain::settings::Settings;
use crate::error::AppResult;

static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("./migrations");

/// Abre (o crea) la base de datos en `path` y aplica las migraciones pendientes.
pub async fn open(path: &Path) -> AppResult<SqlitePool> {
    let options = SqliteConnectOptions::new()
        .filename(path)
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal);
    let pool = SqlitePoolOptions::new()
        .max_connections(4)
        .connect_with(options)
        .await?;
    MIGRATOR.run(&pool).await?;
    Ok(pool)
}

/// Base de datos en memoria con migraciones aplicadas (tests).
pub async fn open_in_memory() -> AppResult<SqlitePool> {
    let options = SqliteConnectOptions::from_str("sqlite::memory:")?;
    // Una sola conexión: cada conexión en memoria sería una base distinta.
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await?;
    MIGRATOR.run(&pool).await?;
    Ok(pool)
}

#[derive(Clone)]
pub struct SettingsStore {
    pool: SqlitePool,
}

impl SettingsStore {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }

    pub async fn load(&self) -> AppResult<Settings> {
        let rows = sqlx::query("SELECT key, value FROM settings")
            .fetch_all(&self.pool)
            .await?;
        let pairs: Vec<(String, String)> = rows
            .iter()
            .map(|r| (r.get::<String, _>("key"), r.get::<String, _>("value")))
            .collect();
        Ok(Settings::from_pairs(
            pairs.iter().map(|(k, v)| (k.as_str(), v.as_str())),
        ))
    }

    /// Valida y guarda todos los ajustes en una transacción.
    pub async fn save(&self, settings: &Settings) -> AppResult<()> {
        settings.validate()?;
        let mut tx = self.pool.begin().await?;
        for (key, value) in settings.to_pairs() {
            sqlx::query(
                "INSERT INTO settings (key, value) VALUES (?1, ?2) \
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value, \
                 updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')",
            )
            .bind(key)
            .bind(value)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::AppError;

    #[tokio::test]
    async fn empty_db_returns_defaults() {
        let store = SettingsStore::new(open_in_memory().await.unwrap());
        assert_eq!(store.load().await.unwrap(), Settings::default());
    }

    #[tokio::test]
    async fn save_and_load_roundtrip() {
        let store = SettingsStore::new(open_in_memory().await.unwrap());
        let s = Settings {
            ui_language: "en".into(),
            transcription_languages: vec!["en".into(), "es".into()],
            demo_mode: false,
        };
        store.save(&s).await.unwrap();
        assert_eq!(store.load().await.unwrap(), s);
        // Sobrescribir.
        let s2 = Settings {
            demo_mode: true,
            ..s
        };
        store.save(&s2).await.unwrap();
        assert_eq!(store.load().await.unwrap(), s2);
    }

    #[tokio::test]
    async fn invalid_settings_are_not_saved() {
        let store = SettingsStore::new(open_in_memory().await.unwrap());
        let bad = Settings {
            ui_language: "fr".into(),
            ..Default::default()
        };
        assert!(matches!(
            store.save(&bad).await,
            Err(AppError::Validation(_))
        ));
        assert_eq!(store.load().await.unwrap(), Settings::default());
    }

    #[tokio::test]
    async fn file_db_persists_between_opens() {
        let dir = std::env::temp_dir().join(format!("mc-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("app.db");
        {
            let store = SettingsStore::new(open(&path).await.unwrap());
            store
                .save(&Settings {
                    demo_mode: false,
                    ..Default::default()
                })
                .await
                .unwrap();
        }
        let store = SettingsStore::new(open(&path).await.unwrap());
        assert!(!store.load().await.unwrap().demo_mode);
        drop(store);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
