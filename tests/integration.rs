use racebin::accounts::{self as accounts, api_keys};
use racebin::database::{copy_database, Database, DatabaseKind};
use racebin::pastes::{NewAttachment, PasteInput, PasteQuery, PasteService, Principal};

fn attachment(filename: &str, storage_key: &str, size_bytes: i64) -> NewAttachment {
    NewAttachment {
        filename: filename.to_string(),
        storage_key: storage_key.to_string(),
        size_bytes,
    }
}
use std::path::{Path, PathBuf};

#[path = "integration/backend.rs"]
mod backend;
#[path = "integration/cache.rs"]
mod cache;
#[path = "integration/concurrency.rs"]
mod concurrency;
#[path = "integration/copy.rs"]
mod copy;
#[path = "integration/hot_paths.rs"]
mod hot_paths;
#[path = "integration/http.rs"]
mod http;
#[path = "integration/migration.rs"]
mod migration;
#[path = "integration/owner_read.rs"]
mod owner_read;
#[path = "integration/paste_security.rs"]
mod paste_security;
#[path = "integration/runners.rs"]
mod runners;
#[path = "integration/uploads.rs"]
mod uploads;

fn sqlite_url(data_dir: &Path) -> String {
    format!(
        "sqlite://{}?mode=rwc",
        data_dir.join("database.sqlite").display()
    )
}

async fn sqlite_repository(label: &str) -> (Database, PathBuf) {
    let data_dir = std::env::temp_dir().join(format!("racebin-{label}-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&data_dir).unwrap();
    let repository = Database::open(&sqlite_url(&data_dir), &data_dir)
        .await
        .unwrap();
    repository.migrate().await.unwrap();
    (repository, data_dir)
}

async fn insert_user(repo: &Database, id: i64, username: &str, role: &str) {
    sqlx::query(
        "INSERT INTO users(id,username,password_hash,role,enabled,password_change_required,created_at)
         VALUES($1,$2,$3,$4,1,0,$5)",
    )
    .bind(id)
    .bind(username)
    .bind(accounts::password_hash("correct horse battery staple").unwrap())
    .bind(role)
    .bind(racebin::time::unix_timestamp())
    .execute(repo.pool())
    .await
    .unwrap();
    if repo.kind() == DatabaseKind::Postgres {
        sqlx::query(
            "SELECT setval(pg_get_serial_sequence('users','id'),
                           (SELECT max(id) FROM users),TRUE)",
        )
        .execute(repo.pool())
        .await
        .unwrap();
    }
}

fn principal(id: i64, username: &str, role: &str) -> Principal {
    Principal::Session(accounts::SessionUser {
        session_id: 0,
        user: accounts::User {
            id,
            username: username.to_string(),
            role: role.to_string(),
            is_owner: role == "admin",
            enabled: true,
            password_change_required: false,
        },
        csrf_token: format!("csrf-{id}"),
        reauthenticated_at: None,
    })
}

fn paste_input(title: &str, visibility: &str) -> PasteInput {
    PasteInput {
        title: Some(title.to_string()),
        content: Some(format!("content for {title}")),
        content_kind: Some("text".to_string()),
        language: Some("plaintext".to_string()),
        visibility: Some(visibility.to_string()),
        expires_at: None,
        read_limit: None,
        folder_id: None,
    }
}
