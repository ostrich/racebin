use super::*;
use crate::upload_storage::old_enough_for_cleanup;
use tokio::fs;

pub(crate) fn path(root: &Path, key: &str, thumbnail: bool) -> DomainResult<PathBuf> {
    if key.len() != 32 || !key.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err(DomainError::internal("Invalid hosted file key"));
    }
    Ok(root
        .join("uploads")
        .join(if thumbnail { "thumbnails" } else { "originals" })
        .join(key))
}
pub async fn thumbnail(db: &Database, upload: &Upload) -> DomainResult<PathBuf> {
    let target = path(&db.data_dir, &upload.storage_key, true)?;
    if fs::try_exists(&target)
        .await
        .map_err(DomainError::internal)?
    {
        return Ok(target);
    }
    let image = images::decode(path(&db.data_dir, &upload.storage_key, false)?, 64).await?;
    let mut staged = stage_thumbnail(db, &image.thumbnail).await?;
    staged
        .promote_to(target.clone())
        .await
        .map_err(DomainError::internal)?;
    staged.commit().map_err(DomainError::internal)?;
    Ok(target)
}
pub(super) async fn stage_thumbnail(db: &Database, bytes: &[u8]) -> DomainResult<StagedUpload> {
    let staged = StagedUpload::stage_in(
        &db.data_dir.join("uploads"),
        db.upload_leases(),
        String::new(),
    )
    .await
    .map_err(DomainError::internal)?;
    fs::write(staged.path(), bytes)
        .await
        .map_err(DomainError::internal)?;
    Ok(staged)
}
pub(super) async fn remove_files(db: &Database, key: &str) {
    for thumb in [true, false] {
        if let Ok(file) = path(&db.data_dir, key, thumb) {
            let _ = fs::remove_file(file).await;
        }
    }
}

pub(crate) async fn reconcile(db: &Database, now: i64) -> Result<(), String> {
    let keys: Vec<String> =
        sqlx::query_scalar("DELETE FROM uploads WHERE expires_at<=$1 RETURNING storage_key")
            .bind(now)
            .fetch_all(db.pool())
            .await
            .map_err(|e| e.to_string())?;
    for key in keys {
        remove_files(db, &key).await;
    }
    for dir in [".staging", "originals", "thumbnails"] {
        let mut entries = match fs::read_dir(db.data_dir.join("uploads").join(dir)).await {
            Ok(v) => v,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e.to_string()),
        };
        while let Some(entry) = entries.next_entry().await.map_err(|e| e.to_string())? {
            let path = entry.path();
            if !old_enough_for_cleanup(&path, now).await {
                continue;
            }
            let Some(_lease) = db.upload_leases().claim_cleanup(&path) else {
                continue;
            };
            if dir != ".staging" {
                let referenced: Option<i64> =
                    sqlx::query_scalar("SELECT 1 FROM uploads WHERE storage_key=$1")
                        .bind(entry.file_name().to_string_lossy().into_owned())
                        .fetch_optional(db.pool())
                        .await
                        .map_err(|e| e.to_string())?;
                if referenced.is_some() {
                    continue;
                }
            }
            let _ = fs::remove_file(path).await;
        }
    }
    Ok(())
}
