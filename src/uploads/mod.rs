mod images;
mod listing;
pub(crate) mod storage;
pub use listing::{list, Filter};

use crate::{
    database::Database,
    domain_error::{DomainError, DomainResult},
    pastes::Principal,
    time::unix_timestamp,
    upload_storage::StagedUpload,
};
use std::path::{Path, PathBuf};

#[derive(sqlx::FromRow)]
pub struct Upload {
    pub id: String,
    pub owner_id: i64,
    pub folder_id: Option<i64>,
    #[sqlx(default)]
    pub owner_username: Option<String>,
    pub filename: String,
    pub title: String,
    pub kind: String,
    pub storage_key: String,
    pub media_type: String,
    pub size_bytes: i64,
    pub width: Option<i64>,
    pub height: Option<i64>,
    pub visibility: String,
    pub expires_at: Option<i64>,
    pub created_at: i64,
    pub updated_at: i64,
    pub revision: i64,
    fingerprint: Option<String>,
}
pub fn etag(id: &str, revision: i64) -> String {
    format!("\"upload-{id}-{revision}\"")
}
impl Upload {
    pub fn can(&self, p: &Principal, scope: &str) -> bool {
        p.can("upload:manage")
            || (p.user_id() == Some(self.owner_id)
                && (matches!(p, Principal::Session(_)) || p.can(scope)))
    }
    pub fn etag(&self) -> String {
        etag(&self.id, self.revision)
    }
}

#[derive(serde::Serialize, utoipa::ToSchema)]
pub struct Hosting {
    pub image_hosting: bool,
    pub file_hosting: bool,
    pub upload_quota_bytes: i64,
    pub upload_bytes: i64,
    pub upload_count: i64,
    pub image_limit_mib: i64,
    pub file_limit_mib: i64,
    pub image_megapixels: i64,
}
impl Hosting {
    pub fn limit(&self, kind: &str) -> DomainResult<usize> {
        match kind {
            "image" if self.image_hosting => Ok(self.image_limit_mib as usize * 1024 * 1024),
            "file" if self.file_hosting => Ok(self.file_limit_mib as usize * 1024 * 1024),
            "file" | "image" => Err(DomainError::forbidden(
                "Hosting is not enabled for this account",
            )),
            _ => Err(DomainError::validation("Kind must be image or file")),
        }
    }
}

pub async fn hosting(db: &Database, id: i64) -> DomainResult<Hosting> {
    use sqlx::Row;
    let row = sqlx::query(
        "SELECT u.image_hosting, u.file_hosting, u.upload_quota_bytes,
           CAST(COALESCE(SUM(b.size_bytes),0) AS BIGINT) AS upload_bytes,
           COUNT(b.id) AS upload_count, s.image_limit_mib, s.file_limit_mib, s.image_megapixels
         FROM users u CROSS JOIN instance_settings s
         LEFT JOIN uploads b ON b.owner_id=u.id
         WHERE u.id=$1 AND u.enabled=1 AND s.id=1
         GROUP BY u.id,s.id",
    )
    .bind(id)
    .fetch_one(db.pool())
    .await?;
    Ok(Hosting {
        image_hosting: row.try_get::<i64, _>("image_hosting")? != 0,
        file_hosting: row.try_get::<i64, _>("file_hosting")? != 0,
        upload_quota_bytes: row.try_get("upload_quota_bytes")?,
        upload_bytes: row.try_get("upload_bytes")?,
        upload_count: row.try_get("upload_count")?,
        image_limit_mib: row.try_get("image_limit_mib")?,
        file_limit_mib: row.try_get("file_limit_mib")?,
        image_megapixels: row.try_get("image_megapixels")?,
    })
}

pub fn account(p: &Principal, scope: &str) -> DomainResult<i64> {
    p.user_id()
        .filter(|_| matches!(p, Principal::Session(_)) || p.can(scope))
        .ok_or_else(|| {
            DomainError::forbidden(format!("A personal account with {scope} is required"))
        })
}

pub fn missing() -> DomainError {
    DomainError::not_found("Upload not found")
}

pub async fn find(db: &Database, id: &str) -> DomainResult<Upload> {
    sqlx::query_as("SELECT * FROM uploads WHERE id=$1 AND (expires_at IS NULL OR expires_at>$2)")
        .bind(id)
        .bind(unix_timestamp())
        .fetch_optional(db.pool())
        .await?
        .ok_or_else(missing)
}

pub async fn read(db: &Database, p: &Principal, id: &str) -> DomainResult<Upload> {
    let upload = find(db, id).await?;
    if upload.visibility == "private" && !upload.can(p, "upload:read") {
        return Err(missing());
    }
    Ok(upload)
}
#[derive(serde::Serialize)]
pub struct Metadata {
    // Keep the fingerprint of existing unfiled requests stable.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub folder_id: Option<i64>,
    pub title: String,
    pub visibility: String,
    pub expires_at: Option<i64>,
}
impl Metadata {
    fn validate(&self) -> DomainResult<()> {
        if self.title.chars().count() > crate::limits::MAX_TITLE_CHARACTERS
            || !matches!(self.visibility.as_str(), "private" | "unlisted")
            || self.expires_at.is_some_and(|v| v <= unix_timestamp())
        {
            return Err(DomainError::validation(
                "Invalid title, visibility or expiration",
            ));
        }
        Ok(())
    }
}

pub async fn create(
    db: &Database,
    p: &Principal,
    kind: &str,
    meta: Metadata,
    mut file: StagedUpload,
    key: Option<String>,
) -> DomainResult<(Upload, bool)> {
    let owner = account(p, "upload:write")?;
    let policy = hosting(db, owner).await?;
    if file.size_bytes > policy.limit(kind)? as i64 {
        return Err(DomainError::payload_too_large(
            "upload_limit",
            "Upload exceeds the site limit",
        ));
    }
    if file.size_bytes == 0 {
        return Err(DomainError::unprocessable(
            "empty_upload",
            "The file is empty",
        ));
    }
    let preview = if kind == "image" {
        Some(images::decode(file.path().into(), policy.image_megapixels).await?)
    } else {
        None
    };
    let mut thumb = if let Some(image) = &preview {
        Some(storage::stage_thumbnail(db, &image.thumbnail).await?)
    } else {
        None
    };
    let fingerprint = crate::crypto::sha256_hex(
        serde_json::to_vec(&(kind, &meta, &file.filename, &file.digest))
            .map_err(DomainError::internal)?,
    );
    let hash = key.map(crate::crypto::sha256_hex);
    let id = uuid::Uuid::new_v4().simple().to_string()[..24].to_owned();
    file.promote_to(storage::path(&db.data_dir, &file.storage_key, false)?)
        .await
        .map_err(DomainError::internal)?;
    if let Some(t) = &mut thumb {
        t.promote_to(storage::path(&db.data_dir, &file.storage_key, true)?)
            .await
            .map_err(DomainError::internal)?;
    }
    let _guard = db.lock_writes().await;
    let policy = hosting(db, owner).await?;
    if file.size_bytes > policy.limit(kind)? as i64
        || preview
            .as_ref()
            .is_some_and(|x| x.width * x.height > policy.image_megapixels * 1_000_000)
    {
        return Err(DomainError::payload_too_large(
            "upload_limit",
            "Upload exceeds the site limit",
        ));
    }
    let mut tx = db.pool().begin().await?;
    let now = unix_timestamp();
    if let Some(hash) = &hash {
        if let Some(existing) = sqlx::query_as::<_, Upload>(
            "SELECT * FROM uploads WHERE owner_id=$1 AND request_key=$2",
        )
        .bind(owner)
        .bind(hash)
        .fetch_optional(&mut *tx)
        .await?
        {
            if existing.fingerprint.as_ref() != Some(&fingerprint)
                || existing.expires_at.is_some_and(|v| v <= now)
            {
                return Err(DomainError::conflict(
                    "key_reused",
                    "Idempotency key already used",
                ));
            }
            return Ok((existing, true));
        }
    }
    meta.validate()?;
    db.upload_folders().validate(owner, meta.folder_id).await?;
    let mime = preview
        .as_ref()
        .map_or("application/octet-stream", |x| x.mime);
    // Recheck the current quota and grants at publication, not just before streaming.
    let row = sqlx::query_as::<_, Upload>(
        "INSERT INTO uploads(id,owner_id,kind,filename,title,media_type,size_bytes,storage_key,
            width,height,visibility,expires_at,created_at,updated_at,request_key,fingerprint,folder_id)
         SELECT $1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$13,$14,$15,$16 FROM users u
         WHERE u.id=$2 AND u.enabled=1 AND (($3='image' AND image_hosting=1) OR ($3='file' AND file_hosting=1))
         AND upload_quota_bytes >= $7 + COALESCE((SELECT SUM(size_bytes) FROM uploads WHERE owner_id=u.id),0) RETURNING *",
    )
    .bind(&id)
    .bind(owner)
    .bind(kind)
    .bind(&file.filename)
    .bind(meta.title.trim())
    .bind(mime)
    .bind(file.size_bytes)
    .bind(&file.storage_key)
    .bind(preview.as_ref().map(|x| x.width))
    .bind(preview.as_ref().map(|x| x.height))
    .bind(meta.visibility)
    .bind(meta.expires_at)
    .bind(now)
    .bind(hash)
    .bind(fingerprint)
    .bind(meta.folder_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| {
        DomainError::conflict("upload_quota", "Upload exceeds the available storage quota")
    })?;
    // Cancellation during COMMIT must never delete a file referenced by committed metadata.
    // Ambiguous failures leave only recoverable orphan files.
    tokio::spawn(async move {
        let result = tx.commit().await;
        file.commit().map_err(DomainError::internal)?;
        if let Some(t) = &mut thumb {
            t.commit().map_err(DomainError::internal)?;
        }
        result.map_err(DomainError::from)
    })
    .await
    .map_err(DomainError::internal)??;
    Ok((row, false))
}

pub async fn update(
    db: &Database,
    p: &Principal,
    row: &Upload,
    meta: Metadata,
) -> DomainResult<Upload> {
    if !row.can(p, "upload:write") {
        return Err(missing());
    }
    meta.validate()?;
    let _guard = db.lock_writes().await;
    if meta.folder_id != row.folder_id {
        if p.user_id() != Some(row.owner_id) {
            return Err(DomainError::forbidden(
                "Only the owner can organize uploads",
            ));
        }
        db.upload_folders()
            .validate(row.owner_id, meta.folder_id)
            .await?;
    }
    sqlx::query_as(
        "UPDATE uploads SET title=$1,visibility=$2,expires_at=$3,folder_id=$7,updated_at=$4,revision=revision+1
         WHERE id=$5 AND revision=$6 AND (expires_at IS NULL OR expires_at>$4) RETURNING *",
    )
    .bind(meta.title.trim())
    .bind(meta.visibility)
    .bind(meta.expires_at)
    .bind(unix_timestamp())
    .bind(&row.id)
    .bind(row.revision)
    .bind(meta.folder_id)
    .fetch_optional(db.pool())
    .await?
    .ok_or_else(|| DomainError::precondition("Upload changed"))
}

pub async fn delete(db: &Database, p: &Principal, row: &Upload) -> DomainResult<()> {
    if !row.can(p, "upload:delete") {
        return Err(missing());
    }
    if sqlx::query("DELETE FROM uploads WHERE id=$1 AND revision=$2")
        .bind(&row.id)
        .bind(row.revision)
        .execute(db.pool())
        .await?
        .rows_affected()
        != 1
    {
        return Err(DomainError::precondition("Upload changed"));
    }
    storage::remove_files(db, &row.storage_key).await;
    Ok(())
}
