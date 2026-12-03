//! Persistencia local en SQLite (`sqlx`), con migraciones versionadas en `src-tauri/migrations`.
//! Por defecto solo se guardan ajustes y guiones; nunca audio ni credenciales (D-003).

use std::path::Path;
use std::str::FromStr;

use sqlx::Row;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePool, SqlitePoolOptions};

use crate::domain::script::{Script, ScriptDraft, ScriptSummary, Section, words};
use crate::domain::settings::Settings;
use crate::error::{AppError, AppResult};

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

    /// Valor crudo de una clave que no forma parte de `Settings` (p. ej. preferencias en JSON).
    pub async fn get_raw(&self, key: &str) -> AppResult<Option<String>> {
        Ok(sqlx::query("SELECT value FROM settings WHERE key = ?1")
            .bind(key)
            .fetch_optional(&self.pool)
            .await?
            .map(|r| r.get::<String, _>("value")))
    }

    pub async fn set_raw(&self, key: &str, value: &str) -> AppResult<()> {
        sqlx::query(
            "INSERT INTO settings (key, value) VALUES (?1, ?2) \
             ON CONFLICT(key) DO UPDATE SET value = excluded.value, \
             updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')",
        )
        .bind(key)
        .bind(value)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn delete_raw(&self, key: &str) -> AppResult<()> {
        sqlx::query("DELETE FROM settings WHERE key = ?1")
            .bind(key)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Borra todos los ajustes, preferencias y posiciones («Borrar todos mis datos»).
    pub async fn clear(&self) -> AppResult<()> {
        sqlx::query("DELETE FROM settings")
            .execute(&self.pool)
            .await?;
        Ok(())
    }
}

/// Guiones del teleprompter.
#[derive(Clone)]
pub struct ScriptStore {
    pool: SqlitePool,
}

impl ScriptStore {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }

    pub async fn list(&self) -> AppResult<Vec<ScriptSummary>> {
        let rows = sqlx::query(
            "SELECT s.id, s.title, s.revision, s.updated_at, \
             (SELECT group_concat(content, ' ') FROM script_sections WHERE script_id = s.id) AS text, \
             (SELECT count(*) FROM script_sections WHERE script_id = s.id) AS sections \
             FROM scripts s ORDER BY s.updated_at DESC",
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .iter()
            .map(|r| ScriptSummary {
                id: r.get("id"),
                title: r.get("title"),
                revision: r.get("revision"),
                updated_at: r.get("updated_at"),
                sections: r.get::<i64, _>("sections") as usize,
                words: words(&r.get::<Option<String>, _>("text").unwrap_or_default()).len(),
            })
            .collect())
    }

    pub async fn get(&self, id: &str) -> AppResult<Script> {
        let row = sqlx::query(
            "SELECT id, title, language, target_minutes, revision FROM scripts WHERE id = ?1",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await?
        .ok_or_else(|| AppError::Validation("el guion no existe".into()))?;
        let sections = sqlx::query(
            "SELECT id, title, content FROM script_sections WHERE script_id = ?1 ORDER BY order_index",
        )
        .bind(id)
        .fetch_all(&self.pool)
        .await?
        .iter()
        .map(|r| Section {
            id: r.get("id"),
            title: r.get("title"),
            content: r.get("content"),
        })
        .collect();
        Ok(Script {
            id: row.get("id"),
            title: row.get("title"),
            language: row.get("language"),
            target_minutes: row.get("target_minutes"),
            revision: row.get("revision"),
            sections,
        })
    }

    /// Valida y guarda el borrador en una transacción; devuelve el guion con su nueva revisión.
    pub async fn save(&self, draft: &ScriptDraft) -> AppResult<Script> {
        draft.validate()?;
        let mut tx = self.pool.begin().await?;
        let id = match &draft.id {
            Some(id) => {
                let updated = sqlx::query(
                    "UPDATE scripts SET title = ?2, language = ?3, target_minutes = ?4, \
                     revision = revision + 1, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') \
                     WHERE id = ?1",
                )
                .bind(id)
                .bind(draft.title.trim())
                .bind(&draft.language)
                .bind(draft.target_minutes)
                .execute(&mut *tx)
                .await?;
                if updated.rows_affected() == 0 {
                    return Err(AppError::Validation("el guion no existe".into()));
                }
                sqlx::query("DELETE FROM script_sections WHERE script_id = ?1")
                    .bind(id)
                    .execute(&mut *tx)
                    .await?;
                id.clone()
            }
            None => {
                let id = uuid::Uuid::new_v4().to_string();
                sqlx::query(
                    "INSERT INTO scripts (id, title, language, target_minutes) VALUES (?1, ?2, ?3, ?4)",
                )
                .bind(&id)
                .bind(draft.title.trim())
                .bind(&draft.language)
                .bind(draft.target_minutes)
                .execute(&mut *tx)
                .await?;
                id
            }
        };
        for (i, sec) in draft.sections.iter().enumerate() {
            sqlx::query(
                "INSERT INTO script_sections (id, script_id, order_index, title, content) \
                 VALUES (?1, ?2, ?3, ?4, ?5)",
            )
            .bind(uuid::Uuid::new_v4().to_string())
            .bind(&id)
            .bind(i as i64)
            .bind(sec.title.trim())
            .bind(&sec.content)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        self.get(&id).await
    }

    pub async fn delete(&self, id: &str) -> AppResult<()> {
        let mut tx = self.pool.begin().await?;
        sqlx::query("DELETE FROM script_sections WHERE script_id = ?1")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        sqlx::query("DELETE FROM scripts WHERE id = ?1")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(())
    }

    /// Borra todos los guiones con sus secciones.
    pub async fn delete_all(&self) -> AppResult<()> {
        let mut tx = self.pool.begin().await?;
        sqlx::query("DELETE FROM script_sections")
            .execute(&mut *tx)
            .await?;
        sqlx::query("DELETE FROM scripts").execute(&mut *tx).await?;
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

    fn script_draft(id: Option<String>, title: &str, sections: &[(&str, &str)]) -> ScriptDraft {
        ScriptDraft {
            id,
            title: title.into(),
            language: "es".into(),
            target_minutes: Some(15.0),
            sections: sections
                .iter()
                .map(|(t, c)| crate::domain::script::SectionDraft {
                    title: (*t).into(),
                    content: (*c).into(),
                })
                .collect(),
        }
    }

    #[tokio::test]
    async fn scripts_roundtrip_with_revisions_and_order() {
        let store = ScriptStore::new(open_in_memory().await.unwrap());
        let created = store
            .save(&script_draft(
                None,
                " Tesis ",
                &[("Intro", "Hola a todos."), ("Cierre", "Gracias.")],
            ))
            .await
            .unwrap();
        assert_eq!((created.title.as_str(), created.revision), ("Tesis", 1));
        assert_eq!(created.sections[1].title, "Cierre");

        let updated = store
            .save(&script_draft(
                Some(created.id.clone()),
                "Tesis v2",
                &[("Cierre", "Gracias."), ("Intro", "Hola a todos de nuevo.")],
            ))
            .await
            .unwrap();
        assert_eq!(updated.revision, 2);
        assert_eq!(updated.sections[0].title, "Cierre");
        assert_eq!(updated.word_count(), 6);

        let list = store.list().await.unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!((list[0].sections, list[0].words), (2, 6));

        store.delete(&created.id).await.unwrap();
        assert!(store.list().await.unwrap().is_empty());
        assert!(store.get(&created.id).await.is_err());
    }

    #[tokio::test]
    async fn invalid_or_unknown_scripts_are_not_saved() {
        let store = ScriptStore::new(open_in_memory().await.unwrap());
        assert!(
            store
                .save(&script_draft(None, "", &[("a", "b")]))
                .await
                .is_err()
        );
        assert!(
            store
                .save(&script_draft(Some("no-existe".into()), "T", &[("a", "b")]))
                .await
                .is_err()
        );
        assert!(store.list().await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn raw_keys() {
        let store = SettingsStore::new(open_in_memory().await.unwrap());
        assert_eq!(store.get_raw("x").await.unwrap(), None);
        store.set_raw("x", "1").await.unwrap();
        store.set_raw("x", "2").await.unwrap();
        assert_eq!(store.get_raw("x").await.unwrap().as_deref(), Some("2"));
        store.delete_raw("x").await.unwrap();
        assert_eq!(store.get_raw("x").await.unwrap(), None);
    }

    #[tokio::test]
    async fn delete_everything() {
        let pool = open_in_memory().await.unwrap();
        let settings = SettingsStore::new(pool.clone());
        let scripts = ScriptStore::new(pool);
        settings.set_raw("a", "1").await.unwrap();
        settings
            .save(&Settings {
                demo_mode: false,
                ..Settings::default()
            })
            .await
            .unwrap();
        scripts
            .save(&script_draft(None, "T", &[("A", "uno dos")]))
            .await
            .unwrap();
        settings.clear().await.unwrap();
        scripts.delete_all().await.unwrap();
        assert_eq!(settings.get_raw("a").await.unwrap(), None);
        assert_eq!(settings.load().await.unwrap(), Settings::default());
        assert!(scripts.list().await.unwrap().is_empty());
    }
}
