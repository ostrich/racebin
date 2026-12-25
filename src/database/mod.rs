use sqlx::any::{install_default_drivers, AnyPoolOptions};
use sqlx::AnyPool;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Once};
use tokio::sync::{Mutex, MutexGuard};

mod copy;
pub use copy::copy_database;

static INSTALL_DRIVERS: Once = Once::new();
static SQLITE_MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("migrations/sqlite");
static POSTGRES_MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("migrations/postgres");

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DatabaseKind {
    Sqlite,
    Postgres,
}

#[derive(Clone)]
pub struct Database {
    pool: AnyPool,
    kind: DatabaseKind,
    write_lock: Arc<Mutex<()>>,
    upload_leases: crate::upload_storage::UploadLeaseRegistry,
    pub data_dir: PathBuf,
}

impl Database {
    pub async fn open(database_url: &str, data_dir: impl AsRef<Path>) -> Result<Self, String> {
        INSTALL_DRIVERS.call_once(install_default_drivers);
        let kind = database_kind(database_url)?;
        let pool = AnyPoolOptions::new()
            .max_connections(if kind == DatabaseKind::Sqlite { 16 } else { 32 })
            .after_connect(move |connection, _| {
                Box::pin(async move {
                    if kind == DatabaseKind::Sqlite {
                        sqlx::query("PRAGMA foreign_keys=ON")
                            .execute(&mut *connection)
                            .await?;
                        sqlx::query("PRAGMA journal_mode=WAL")
                            .execute(&mut *connection)
                            .await?;
                        sqlx::query("PRAGMA busy_timeout=5000")
                            .execute(&mut *connection)
                            .await?;
                    }
                    Ok(())
                })
            })
            .connect(database_url)
            .await
            .map_err(|error| format!("database connection failed: {error}"))?;
        let repository = Self {
            pool,
            kind,
            write_lock: Arc::new(Mutex::new(())),
            upload_leases: crate::upload_storage::UploadLeaseRegistry::default(),
            data_dir: data_dir.as_ref().to_path_buf(),
        };
        Ok(repository)
    }

    pub fn pool(&self) -> &AnyPool {
        &self.pool
    }

    pub fn kind(&self) -> DatabaseKind {
        self.kind
    }

    pub async fn lock_writes(&self) -> MutexGuard<'_, ()> {
        self.write_lock.lock().await
    }

    pub(crate) fn upload_leases(&self) -> crate::upload_storage::UploadLeaseRegistry {
        self.upload_leases.clone()
    }

    pub async fn migrate(&self) -> Result<(), String> {
        self.prepare_markdown_migration().await?;
        if self.kind == DatabaseKind::Sqlite {
            SQLITE_MIGRATOR
                .run(&self.pool)
                .await
                .map_err(|error| format!("SQLite migration failed: {error}"))?;
        } else {
            POSTGRES_MIGRATOR
                .run(&self.pool)
                .await
                .map_err(|error| format!("PostgreSQL migration failed: {error}"))?;
        }
        Ok(())
    }

    async fn prepare_markdown_migration(&self) -> Result<(), String> {
        let has_document = match self.kind {
            DatabaseKind::Sqlite => sqlx::query("SELECT name FROM pragma_table_info('pastes') WHERE name='document_json'")
                .fetch_optional(&self.pool).await.map_err(|error| error.to_string())?.is_some(),
            DatabaseKind::Postgres => sqlx::query("SELECT column_name FROM information_schema.columns WHERE table_schema=current_schema() AND table_name='pastes' AND column_name='document_json'")
                .fetch_optional(&self.pool).await.map_err(|error| error.to_string())?.is_some(),
        };
        if !has_document {
            return Ok(());
        }
        use sqlx::Row;
        let has_revision = match self.kind {
            DatabaseKind::Sqlite => sqlx::query("SELECT name FROM pragma_table_info('pastes') WHERE name='revision'").fetch_optional(&self.pool).await.map_err(|e| e.to_string())?.is_some(),
            DatabaseKind::Postgres => sqlx::query("SELECT column_name FROM information_schema.columns WHERE table_schema=current_schema() AND table_name='pastes' AND column_name='revision'").fetch_optional(&self.pool).await.map_err(|e| e.to_string())?.is_some(),
        };
        let mut after = String::new();
        loop {
            let rows = sqlx::query(
                "SELECT id,document_json FROM pastes
                 WHERE content_kind='rich_text' AND id>$1 ORDER BY id LIMIT 100",
            )
            .bind(&after)
            .fetch_all(&self.pool)
            .await
            .map_err(|error| error.to_string())?;
            if rows.is_empty() {
                return Ok(());
            }
            let mut converted = Vec::with_capacity(rows.len());
            for row in rows {
                let id: String = row.try_get("id").map_err(|e| e.to_string())?;
                let encoded: String = row
                    .try_get("document_json")
                    .map_err(|_| format!("Rich-text paste {id} has no document"))?;
                let document = serde_json::from_str(&encoded)
                    .map_err(|error| format!("Rich-text paste {id} is invalid: {error}"))?;
                let markdown = crate::pastes::document_to_markdown(&document)
                    .map_err(|error| format!("Cannot migrate paste {id}: {error}"))?;
                crate::pastes::render_markdown(&markdown)
                    .map_err(|error| format!("Cannot migrate paste {id}: {error}"))?;
                after.clone_from(&id);
                converted.push((id, markdown));
            }
            let mut transaction = self.pool.begin().await.map_err(|e| e.to_string())?;
            for (id, markdown) in converted {
                let statement = if has_revision {
                    "UPDATE pastes SET revision=revision+CASE WHEN content<>$1 THEN 1 ELSE 0 END,content=$1 WHERE id=$2"
                } else {
                    "UPDATE pastes SET content=$1 WHERE id=$2"
                };
                sqlx::query(sqlx::AssertSqlSafe(statement))
                    .bind(markdown)
                    .bind(id)
                    .execute(&mut *transaction)
                    .await
                    .map_err(|e| e.to_string())?;
            }
            transaction.commit().await.map_err(|e| e.to_string())?;
        }
    }

    pub async fn purge_expired(&self, now: i64) -> Result<usize, String> {
        let mut tx = self.pool.begin().await.map_err(|e| e.to_string())?;
        sqlx::query("DELETE FROM paste_read_grants WHERE expires_at<=$1")
            .bind(now)
            .execute(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
        sqlx::query("DELETE FROM paste_read_receipts WHERE expires_at<=$1")
            .bind(now)
            .execute(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
        // Keep administrative history; only high-volume sign-in/out events expire.
        sqlx::query("DELETE FROM audit_events WHERE action IN ('auth.login','auth.login_failed','auth.logout') AND created_at<=$1")
            .bind(now - 90 * 86400)
            .execute(&mut *tx)
            .await
            .map_err(|e|e.to_string())?;
        sqlx::query("DELETE FROM auth_attempts WHERE occurred_at<=$1-900")
            .bind(now)
            .execute(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
        sqlx::query("DELETE FROM auth_buckets WHERE window_started_at<=$1-900")
            .bind(now)
            .execute(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
        let paste_ids: Vec<String> = sqlx::query_scalar(
            "DELETE FROM pastes
             WHERE (expires_at IS NOT NULL AND expires_at<=$1)
                OR (consumed_at IS NOT NULL AND consumed_at<=$1-900)
                OR (creation_state='pending' AND created_at<=$1-3600)
             RETURNING id",
        )
        .bind(now)
        .fetch_all(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;
        sqlx::query("DELETE FROM idempotency_records WHERE expires_at<=$1")
            .bind(now)
            .execute(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
        sqlx::query("DELETE FROM sessions WHERE expires_at<=$1")
            .bind(now)
            .execute(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
        sqlx::query("DELETE FROM password_reset_tokens WHERE expires_at<=$1")
            .bind(now)
            .execute(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
        sqlx::query("UPDATE invitations SET token=NULL WHERE token IS NOT NULL AND expires_at<=$1")
            .bind(now)
            .execute(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
        tx.commit().await.map_err(|e| e.to_string())?;
        for paste_id in &paste_ids {
            let _ =
                tokio::fs::remove_dir_all(self.data_dir.join("attachments").join(paste_id)).await;
        }
        let attachment_root = self.data_dir.join("attachments");
        if let Ok(mut entries) = tokio::fs::read_dir(attachment_root).await {
            while let Ok(Some(entry)) = entries.next_entry().await {
                let name = entry.file_name().to_string_lossy().into_owned();
                if name == ".staging" {
                    if let Ok(mut staged) = tokio::fs::read_dir(entry.path()).await {
                        while let Ok(Some(file)) = staged.next_entry().await {
                            let Some(_cleanup_lease) =
                                self.upload_leases.claim_cleanup(&file.path())
                            else {
                                continue;
                            };
                            if crate::upload_storage::old_enough_for_cleanup(&file.path(), now)
                                .await
                            {
                                let _ = tokio::fs::remove_file(file.path()).await;
                            }
                        }
                    }
                    continue;
                }
                if !entry.file_type().await.is_ok_and(|kind| kind.is_dir()) {
                    continue;
                }
                let Some(_cleanup_lease) = self.upload_leases.claim_cleanup(&entry.path()) else {
                    continue;
                };
                let paste_exists: Option<i64> =
                    sqlx::query_scalar("SELECT 1 FROM pastes WHERE id=$1")
                        .bind(&name)
                        .fetch_optional(&self.pool)
                        .await
                        .map_err(|error| error.to_string())?;
                if paste_exists.is_none() {
                    if crate::upload_storage::old_enough_for_cleanup(&entry.path(), now).await {
                        let _ = tokio::fs::remove_dir_all(entry.path()).await;
                    }
                } else {
                    let referenced: std::collections::HashSet<String> =
                        sqlx::query_scalar("SELECT storage_key FROM attachments WHERE paste_id=$1")
                            .bind(&name)
                            .fetch_all(&self.pool)
                            .await
                            .map_err(|error| error.to_string())?
                            .into_iter()
                            .collect();
                    if let Ok(mut files) = tokio::fs::read_dir(entry.path()).await {
                        while let Ok(Some(file)) = files.next_entry().await {
                            let key = file.file_name().to_string_lossy().into_owned();
                            if file.file_type().await.is_ok_and(|kind| kind.is_file())
                                && !referenced.contains(&key)
                                && crate::upload_storage::old_enough_for_cleanup(&file.path(), now)
                                    .await
                            {
                                let _ = tokio::fs::remove_file(file.path()).await;
                            }
                        }
                    }
                }
            }
        }
        crate::uploads::storage::reconcile(self, now).await?;
        Ok(paste_ids.len())
    }
}

/// SQLx Any parses a URL before SQLite decodes the filename. Keep the path
/// opaque so a Windows drive letter is never interpreted as a host and port.
pub fn sqlite_url(data_dir: &Path) -> String {
    let path = data_dir.join("database.sqlite");
    let encoded: String =
        url::form_urlencoded::byte_serialize(path.to_string_lossy().as_bytes()).collect();
    // SQLite percent-decodes paths, but unlike form fields, treats '+' literally.
    format!("sqlite:{}?mode=rwc", encoded.replace('+', "%20"))
}

pub fn database_kind(url: &str) -> Result<DatabaseKind, String> {
    if url.starts_with("sqlite:") {
        Ok(DatabaseKind::Sqlite)
    } else if url.starts_with("postgres:") || url.starts_with("postgresql:") {
        Ok(DatabaseKind::Postgres)
    } else {
        Err("database URL must use sqlite, postgres, or postgresql".to_string())
    }
}

pub(crate) fn literal_like_pattern(value: &str) -> String {
    let escaped = value
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_");
    format!("%{escaped}%")
}

#[cfg(test)]
mod tests;
