use super::{
    lifecycle::{ReadCapabilityExpiry, ReadTransition},
    validation::{authorize_owner, can_read},
    Attachment, Paste, PasteRead,
};
use super::{DomainError, DomainResult, PasteService, Principal};
use crate::crypto::sha256_hex as hash_token;
use crate::time::unix_timestamp;
use sqlx::{Any, Executor};
use uuid::Uuid;
impl PasteService {
    pub async fn get_paste(&self, principal: &Principal, id: &str) -> DomainResult<Option<Paste>> {
        Ok(self
            .find_paste(id)
            .await?
            .filter(|paste| can_read(principal, paste))
            .map(|paste| redact_folder(principal, paste, false)))
    }

    pub async fn get_source(&self, principal: &Principal, id: &str) -> DomainResult<Option<Paste>> {
        let Some(paste) = self.find_paste(id).await? else {
            return Ok(None);
        };
        authorize_owner(principal, &paste, "paste:read")?;
        Ok(Some(redact_folder(principal, paste, false)))
    }

    pub(super) async fn find_paste(&self, id: &str) -> DomainResult<Option<Paste>> {
        self.find_paste_record(id, false).await
    }

    pub(super) async fn find_paste_record_for_attachments(
        &self,
        id: &str,
        include_pending: bool,
    ) -> DomainResult<Option<Paste>> {
        self.find_paste_record(id, include_pending).await
    }

    pub(super) async fn find_paste_record(
        &self,
        id: &str,
        include_pending: bool,
    ) -> DomainResult<Option<Paste>> {
        let creation_filter = if include_pending {
            ""
        } else {
            " AND creation_state='complete'"
        };
        let mut paste = sqlx::query_as::<_, Paste>(
            sqlx::AssertSqlSafe(format!("SELECT id,owner_id,folder_id,title,content,content_kind,language,visibility,created_at,
                    updated_at,modified_at,revision,consumed_at,expires_at,last_read_at,read_count,read_limit
             FROM pastes WHERE id=$1{creation_filter} AND consumed_at IS NULL
               AND (expires_at IS NULL OR expires_at>$2)")),
        )
        .bind(id)
        .bind(unix_timestamp())
        .fetch_optional(self.storage.pool())
        .await
        .map_err(DomainError::internal)?;
        if let Some(value) = &mut paste {
            value.attachments = self.load_attachments(&value.id).await?;
            value.attachment_count = value.attachments.len() as i64;
            value.size_bytes = paste_size(value);
        }
        Ok(paste)
    }

    pub async fn read_paste(
        &self,
        principal: &Principal,
        id: &str,
        idempotency_key: Option<&str>,
    ) -> DomainResult<Option<PasteRead>> {
        let key_hash = idempotency_key
            .map(|key| {
                principal
                    .read_receipt_subject()
                    .map(|subject| hash_token(&format!("read-receipt\0{subject}\0{key}")))
                    .ok_or_else(|| {
                        DomainError::validation_code(
                            "invalid_idempotency_key",
                            "Anonymous consuming reads cannot use Idempotency-Key",
                        )
                    })
            })
            .transpose()?;
        let _write_guard = self.storage.lock_writes().await;
        let mut tx = self
            .storage
            .pool()
            .begin()
            .await
            .map_err(DomainError::internal)?;
        let now = unix_timestamp();
        if let Some(key_hash) = key_hash.as_deref() {
            let replay_expires_at: Option<i64> = sqlx::query_scalar(
                "SELECT expires_at FROM paste_read_receipts
                 WHERE paste_id=$1 AND key_hash=$2 AND expires_at>$3",
            )
            .bind(id)
            .bind(key_hash)
            .bind(now)
            .fetch_optional(&mut *tx)
            .await
            .map_err(DomainError::internal)?;
            if let Some(replay_expires_at) = replay_expires_at {
                let Some(mut paste) = load_paste_for_read(&mut tx, principal, id).await? else {
                    return Ok(None);
                };
                if principal.can_bypass_read_limit(paste.owner_id) {
                    paste = redact_folder(principal, paste, false);
                    tx.commit().await.map_err(DomainError::internal)?;
                    return Ok(Some(PasteRead {
                        paste,
                        grant_token: None,
                        replayed: false,
                    }));
                }
                let expiry = ReadCapabilityExpiry::replay(replay_expires_at, now)
                    .ok_or_else(|| DomainError::internal("Expired read receipt selected"))?;
                let grant_token = create_read_grant(&mut tx, &paste, expiry).await?;
                paste = redact_folder(principal, paste, false);
                tx.commit().await.map_err(DomainError::internal)?;
                return Ok(Some(PasteRead {
                    paste,
                    grant_token,
                    replayed: true,
                }));
            }
        }
        let lock = if self.storage.kind() == crate::database::DatabaseKind::Postgres {
            " FOR UPDATE"
        } else {
            ""
        };
        let mut paste = sqlx::query_as::<_, Paste>(sqlx::AssertSqlSafe(format!(
            "SELECT id,owner_id,folder_id,title,content,content_kind,language,visibility,created_at,
                    updated_at,modified_at,revision,consumed_at,expires_at,last_read_at,read_count,read_limit
             FROM pastes WHERE id=$1 AND creation_state='complete' AND consumed_at IS NULL
               AND (expires_at IS NULL OR expires_at>$2){lock}"
        )))
        .bind(id)
        .bind(now)
        .fetch_optional(&mut *tx)
        .await
        .map_err(DomainError::internal)?;
        let Some(mut paste) = paste.take().filter(|paste| can_read(principal, paste)) else {
            return Ok(None);
        };
        paste.attachments = load_attachments_from(&mut *tx, &paste.id).await?;
        paste.attachment_count = paste.attachments.len() as i64;
        paste.size_bytes = paste_size(&paste);
        let (next_reads, consumed) = match ReadTransition::decide(principal, &paste) {
            ReadTransition::Exempt => {
                tx.commit().await.map_err(DomainError::internal)?;
                return Ok(Some(PasteRead {
                    paste: redact_folder(principal, paste, false),
                    grant_token: None,
                    replayed: false,
                }));
            }
            ReadTransition::Counted { count } => (count, false),
            ReadTransition::Final { count } => (count, true),
        };
        if consumed {
            sqlx::query("UPDATE pastes SET read_count=$2,last_read_at=$3,consumed_at=$3,updated_at=$3,revision=revision+1 WHERE id=$1")
                .bind(&paste.id)
                .bind(next_reads)
                .bind(now)
                .execute(&mut *tx)
                .await
                .map_err(DomainError::internal)?;
        } else {
            sqlx::query("UPDATE pastes SET read_count=$2,last_read_at=$3,updated_at=$3,revision=revision+1 WHERE id=$1")
                .bind(&paste.id)
                .bind(next_reads)
                .bind(now)
                .execute(&mut *tx)
                .await
                .map_err(DomainError::internal)?;
        }
        let grant_expires_at = ReadCapabilityExpiry::fresh(now);
        if let Some(key_hash) = key_hash.as_deref() {
            sqlx::query(
                "INSERT INTO paste_read_receipts(paste_id,key_hash,expires_at) VALUES($1,$2,$3)
                 ON CONFLICT(paste_id,key_hash) DO UPDATE SET expires_at=excluded.expires_at
                 WHERE paste_read_receipts.expires_at <= $4",
            )
            .bind(&paste.id)
            .bind(key_hash)
            .bind(grant_expires_at.timestamp())
            .bind(now)
            .execute(&mut *tx)
            .await
            .map_err(DomainError::internal)?;
        }
        let grant_token = create_read_grant(&mut tx, &paste, grant_expires_at).await?;
        tx.commit().await.map_err(DomainError::internal)?;
        paste.read_count = next_reads;
        paste.last_read_at = Some(now);
        paste.updated_at = paste.last_read_at.unwrap_or(paste.updated_at);
        paste.revision += 1;
        paste.consumed_at = consumed.then_some(paste.updated_at);
        Ok(Some(PasteRead {
            paste: redact_folder(principal, paste, false),
            grant_token,
            replayed: false,
        }))
    }

    pub async fn get_paste_with_grant(&self, id: &str, token: &str) -> DomainResult<Option<Paste>> {
        // Keep validation, content and attachment loading in the same lifecycle
        // critical section as mutations that revoke grants.
        let _write_guard = self.storage.lock_writes().await;
        let mut paste = sqlx::query_as::<_, Paste>(
            "SELECT id,owner_id,folder_id,title,content,content_kind,language,visibility,
                    created_at,updated_at,modified_at,revision,consumed_at,expires_at,last_read_at,read_count,read_limit
             FROM pastes WHERE id=$1 AND creation_state='complete'
               AND EXISTS (SELECT 1 FROM paste_read_grants
                 WHERE paste_id=pastes.id AND token_hash=$2 AND expires_at>$3)",
        )
        .bind(id)
        .bind(hash_token(token))
        .bind(unix_timestamp())
        .fetch_optional(self.storage.pool())
        .await
        .map_err(DomainError::internal)?;
        if let Some(paste) = &mut paste {
            paste.attachments = self.load_attachments(id).await?;
            paste.attachment_count = paste.attachments.len() as i64;
            paste.size_bytes = paste_size(paste);
            paste.folder_id = None;
            paste.owner_id = None;
        }
        Ok(paste)
    }

    async fn load_attachments(&self, paste_id: &str) -> DomainResult<Vec<Attachment>> {
        load_attachments_from(self.storage.pool(), paste_id).await
    }
}

pub(super) fn redact_folder(
    principal: &Principal,
    mut paste: Paste,
    administrative: bool,
) -> Paste {
    if administrative || !principal.owns_paste(paste.owner_id) {
        paste.folder_id = None;
    }
    paste
}

async fn load_paste_for_read(
    transaction: &mut sqlx::Transaction<'_, Any>,
    principal: &Principal,
    id: &str,
) -> DomainResult<Option<Paste>> {
    let mut paste = sqlx::query_as::<_, Paste>(
        "SELECT id,owner_id,folder_id,title,content,content_kind,language,visibility,
                created_at,updated_at,modified_at,revision,consumed_at,expires_at,last_read_at,read_count,read_limit
         FROM pastes WHERE id=$1 AND creation_state='complete'",
    )
    .bind(id)
    .fetch_optional(&mut **transaction)
    .await
    .map_err(DomainError::internal)?;
    let Some(mut paste) = paste.take().filter(|paste| can_read(principal, paste)) else {
        return Ok(None);
    };
    paste.attachments = load_attachments_from(&mut **transaction, id).await?;
    paste.attachment_count = paste.attachments.len() as i64;
    paste.size_bytes = paste_size(&paste);
    Ok(Some(paste))
}

async fn create_read_grant(
    transaction: &mut sqlx::Transaction<'_, Any>,
    paste: &Paste,
    expires_at: ReadCapabilityExpiry,
) -> DomainResult<Option<String>> {
    if paste.read_limit.is_none() {
        return Ok(None);
    }
    let token = format!("rbg_{}", Uuid::new_v4().simple());
    sqlx::query("INSERT INTO paste_read_grants(token_hash,paste_id,expires_at) VALUES($1,$2,$3)")
        .bind(hash_token(&token))
        .bind(&paste.id)
        .bind(expires_at.timestamp())
        .execute(&mut **transaction)
        .await
        .map_err(DomainError::internal)?;
    Ok(Some(token))
}

async fn load_attachments_from<'e, E>(executor: E, paste_id: &str) -> DomainResult<Vec<Attachment>>
where
    E: Executor<'e, Database = Any>,
{
    sqlx::query_as::<_, Attachment>(
        "SELECT id,sort_order,filename,storage_key,size_bytes FROM attachments
         WHERE paste_id=$1 ORDER BY sort_order",
    )
    .bind(paste_id)
    .fetch_all(executor)
    .await
    .map_err(DomainError::internal)
}

fn paste_size(paste: &Paste) -> i64 {
    let attachment_size: i64 = paste
        .attachments
        .iter()
        .map(|attachment| attachment.size_bytes.max(0))
        .sum();
    paste.content.len() as i64 + attachment_size
}
