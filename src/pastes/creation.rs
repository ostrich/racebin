use super::{
    lifecycle::{CreationState, IdempotencyState},
    validation::{validate_input, validated_content},
    CreationOwnership, Paste, PasteCreation, PasteInput,
};
use super::{DomainError, DomainResult, PasteService, Principal};
use crate::crypto::sha256_hex as hash_token;
use crate::time::unix_timestamp;
use uuid::Uuid;
impl PasteService {
    pub async fn create_paste(
        &self,
        principal: &Principal,
        input: &PasteInput,
    ) -> DomainResult<Paste> {
        self.create_paste_with_state(principal, input, CreationState::Complete)
            .await
    }

    async fn create_paste_with_state(
        &self,
        principal: &Principal,
        input: &PasteInput,
        creation_state: CreationState,
    ) -> DomainResult<Paste> {
        let owner = principal
            .user_id()
            .ok_or_else(|| DomainError::forbidden("Authentication required"))?;
        if !principal.can("paste:write") && !matches!(principal, Principal::Session(_)) {
            return Err(DomainError::forbidden("Missing paste:write scope"));
        }
        let now = unix_timestamp();
        validate_input(input, now)?;
        let content_kind = input.content_kind.as_deref().unwrap_or("text");
        let content = validated_content(content_kind, input.content.as_deref().unwrap_or(""))?;
        let id = Uuid::new_v4().simple().to_string()[..24].to_string();
        let folder_id = input.folder_id.flatten();
        self.storage
            .paste_folders()
            .validate(owner, folder_id)
            .await?;
        sqlx::query(
            "INSERT INTO pastes(id,owner_id,folder_id,title,content,content_kind,language,visibility,
                               created_at,updated_at,modified_at,revision,expires_at,last_read_at,read_count,read_limit,creation_state)
             VALUES($1,$2,$3,$4,$5,$6,$7,$8,$9,$9,NULL,1,$10,NULL,0,$11,$12)",
        )
        .bind(&id)
        .bind(owner)
        .bind(folder_id)
        .bind(input.title.as_deref().unwrap_or("").trim())
        .bind(content)
        .bind(content_kind)
        .bind(if content_kind == "text" {
            input.language.as_deref().unwrap_or("plaintext")
        } else {
            "plaintext"
        })
        .bind(input.visibility.as_deref().unwrap_or("unlisted"))
        .bind(now)
        .bind(input.expires_at.flatten())
        .bind(input.read_limit.flatten())
        .bind(creation_state.as_str())
        .execute(self.storage.pool())
        .await
        .map_err(DomainError::internal)?;
        self.find_paste_record(&id, creation_state == CreationState::Pending)
            .await?
            .ok_or_else(|| DomainError::internal("Paste creation failed"))
    }

    pub async fn create_paste_idempotent(
        &self,
        principal: &Principal,
        input: &PasteInput,
        idempotency_key: Option<&str>,
        request_hash: &str,
        attachment_count: usize,
    ) -> DomainResult<PasteCreation> {
        if !principal.can("paste:write") && !matches!(principal, Principal::Session(_)) {
            return Err(DomainError::forbidden("Missing paste:write scope"));
        }
        let Some(key) = idempotency_key else {
            let creation_state = CreationState::for_attachments(attachment_count);
            return self
                .create_paste_with_state(principal, input, creation_state)
                .await
                .map(|paste| match creation_state {
                    CreationState::Complete => PasteCreation::Complete(paste),
                    CreationState::Pending => PasteCreation::Pending {
                        paste,
                        ownership: CreationOwnership::Unkeyed,
                    },
                });
        };
        let owner = principal
            .user_id()
            .ok_or_else(|| DomainError::forbidden("Authentication required"))?;
        let content_kind = input.content_kind.as_deref().unwrap_or("text");
        let content = validated_content(content_kind, input.content.as_deref().unwrap_or(""))?;
        let _guard = self.storage.lock_writes().await;
        let key_hash = hash_token(key);
        let now = unix_timestamp();
        let mut cleanup = self
            .storage
            .pool()
            .begin()
            .await
            .map_err(DomainError::internal)?;
        let stale_paste: Option<String> = sqlx::query_scalar(
            "SELECT paste_id FROM idempotency_records
             WHERE user_id=$1 AND operation='create_paste' AND key_hash=$2
               AND state='pending' AND expires_at<=$3",
        )
        .bind(owner)
        .bind(&key_hash)
        .bind(now)
        .fetch_optional(&mut *cleanup)
        .await
        .map_err(DomainError::internal)?;
        sqlx::query(
            "DELETE FROM idempotency_records
             WHERE user_id=$1 AND operation='create_paste' AND key_hash=$2 AND expires_at<=$3",
        )
        .bind(owner)
        .bind(&key_hash)
        .bind(now)
        .execute(&mut *cleanup)
        .await
        .map_err(DomainError::internal)?;
        if let Some(stale_paste) = stale_paste {
            sqlx::query("DELETE FROM pastes WHERE id=$1 AND owner_id=$2")
                .bind(stale_paste)
                .bind(owner)
                .execute(&mut *cleanup)
                .await
                .map_err(DomainError::internal)?;
        }
        cleanup.commit().await.map_err(DomainError::internal)?;
        if let Some(paste) = self
            .existing_idempotent_create(owner, &key_hash, request_hash)
            .await?
        {
            if !super::validation::can_preview_content(principal, &paste) {
                return Err(DomainError::forbidden(
                    "Reading the current replay response requires paste content access",
                ));
            }
            return Ok(PasteCreation::Replayed(paste));
        }

        validate_input(input, now)?;
        let folder_id = input.folder_id.flatten();
        self.storage
            .paste_folders()
            .validate(owner, folder_id)
            .await?;
        let id = Uuid::new_v4().simple().to_string()[..24].to_string();
        let has_attachments = attachment_count > 0;
        let operation_token = has_attachments.then(|| Uuid::new_v4().simple().to_string());
        let mut tx = self
            .storage
            .pool()
            .begin()
            .await
            .map_err(DomainError::internal)?;
        sqlx::query(
            "INSERT INTO pastes(id,owner_id,folder_id,title,content,content_kind,language,visibility,
                                created_at,updated_at,modified_at,revision,expires_at,last_read_at,read_count,read_limit,creation_state)
             VALUES($1,$2,$3,$4,$5,$6,$7,$8,$9,$9,NULL,1,$10,NULL,0,$11,$12)",
        )
        .bind(&id)
        .bind(owner)
        .bind(folder_id)
        .bind(input.title.as_deref().unwrap_or("").trim())
        .bind(content)
        .bind(content_kind)
        .bind(if content_kind == "text" {
            input.language.as_deref().unwrap_or("plaintext")
        } else {
            "plaintext"
        })
        .bind(input.visibility.as_deref().unwrap_or("unlisted"))
        .bind(now)
        .bind(input.expires_at.flatten())
        .bind(input.read_limit.flatten())
        .bind(CreationState::for_attachments(attachment_count).as_str())
        .execute(&mut *tx)
        .await
        .map_err(DomainError::internal)?;
        let idempotency_insert = sqlx::query(
            "INSERT INTO idempotency_records(user_id,operation,key_hash,request_hash,paste_id,created_at,expires_at,state,owner_token,expected_attachment_count)
             VALUES($1,'create_paste',$2,$3,$4,$5,$6,$7,$8,$9)",
        )
        .bind(owner)
        .bind(&key_hash)
        .bind(request_hash)
        .bind(&id)
        .bind(now)
        .bind(now + if has_attachments { 300 } else { 86400 })
        .bind(if has_attachments { "pending" } else { "completed" })
        .bind(&operation_token)
        .bind(attachment_count as i64)
        .execute(&mut *tx)
        .await;
        if let Err(error) = idempotency_insert {
            tx.rollback().await.map_err(DomainError::internal)?;
            if let Some(paste) = self
                .existing_idempotent_create(owner, &key_hash, request_hash)
                .await?
            {
                if !super::validation::can_preview_content(principal, &paste) {
                    return Err(DomainError::forbidden(
                        "Reading the current replay response requires paste content access",
                    ));
                }
                return Ok(PasteCreation::Replayed(paste));
            }
            return Err(DomainError::internal(error));
        }
        tx.commit().await.map_err(DomainError::internal)?;
        let paste = self
            .find_paste_record(&id, has_attachments)
            .await?
            .ok_or_else(|| DomainError::internal("Paste creation failed"))?;
        Ok(match operation_token {
            Some(token) => PasteCreation::Pending {
                paste,
                ownership: CreationOwnership::Idempotent {
                    key: key.to_owned(),
                    token,
                },
            },
            None => PasteCreation::Complete(paste),
        })
    }

    async fn existing_idempotent_create(
        &self,
        owner: i64,
        key_hash: &str,
        request_hash: &str,
    ) -> DomainResult<Option<Paste>> {
        let existing = sqlx::query(
            "SELECT request_hash,paste_id,state,expected_attachment_count FROM idempotency_records
             WHERE user_id=$1 AND operation='create_paste' AND key_hash=$2 AND expires_at>$3",
        )
        .bind(owner)
        .bind(key_hash)
        .bind(unix_timestamp())
        .fetch_optional(self.storage.pool())
        .await
        .map_err(DomainError::internal)?;
        let Some(row) = existing else {
            return Ok(None);
        };
        use sqlx::Row;
        let stored_hash: String = row.try_get("request_hash").map_err(DomainError::internal)?;
        if stored_hash != request_hash {
            return Err(DomainError::conflict(
                "idempotency_conflict",
                "Idempotency key was already used with a different request",
            ));
        }
        let state = IdempotencyState::parse(
            &row.try_get::<String, _>("state")
                .map_err(DomainError::internal)?,
        )?;
        let paste_id: Option<String> = row.try_get("paste_id").map_err(DomainError::internal)?;
        let paste_id = paste_id.ok_or_else(|| {
            DomainError::conflict(
                "idempotency_resource_gone",
                "Idempotency resource no longer exists",
            )
        })?;
        let paste = self
            .find_paste_record(&paste_id, true)
            .await?
            .filter(|paste| paste.owner_id == Some(owner))
            .ok_or_else(|| {
                DomainError::conflict(
                    "idempotency_resource_gone",
                    "Idempotency resource no longer exists",
                )
            })?;
        if state == IdempotencyState::Pending {
            let expected: i64 = row
                .try_get("expected_attachment_count")
                .map_err(DomainError::internal)?;
            if paste.attachment_count != expected {
                return Err(DomainError::conflict(
                    "idempotency_in_progress",
                    "An equivalent paste creation is still in progress",
                ));
            }
            let mut transaction = self
                .storage
                .pool()
                .begin()
                .await
                .map_err(DomainError::internal)?;
            sqlx::query("UPDATE pastes SET creation_state='complete' WHERE id=$1 AND creation_state='pending'")
                .bind(&paste_id)
                .execute(&mut *transaction)
                .await
                .map_err(DomainError::internal)?;
            sqlx::query(
                "UPDATE idempotency_records SET state='completed',owner_token=NULL,expires_at=$4
                 WHERE user_id=$1 AND operation='create_paste' AND key_hash=$2 AND state='pending' AND paste_id=$3",
            )
            .bind(owner)
            .bind(key_hash)
            .bind(&paste_id)
            .bind(unix_timestamp() + 86400)
            .execute(&mut *transaction)
            .await
            .map_err(DomainError::internal)?;
            transaction.commit().await.map_err(DomainError::internal)?;
        }
        self.find_paste(&paste_id).await
    }

    pub async fn complete_create_idempotency(
        &self,
        principal: &Principal,
        key: &str,
        operation_token: &str,
    ) -> DomainResult<bool> {
        let owner = principal
            .user_id()
            .ok_or_else(|| DomainError::forbidden("Authentication required"))?;
        let _guard = self.storage.lock_writes().await;
        let mut transaction = self
            .storage
            .pool()
            .begin()
            .await
            .map_err(DomainError::internal)?;
        let row = sqlx::query(
            "SELECT paste_id,state,owner_token,expected_attachment_count
             FROM idempotency_records
             WHERE user_id=$1 AND operation='create_paste' AND key_hash=$2",
        )
        .bind(owner)
        .bind(hash_token(key))
        .fetch_optional(&mut *transaction)
        .await
        .map_err(DomainError::internal)?;
        let Some(row) = row else {
            return Ok(false);
        };
        use sqlx::Row;
        let state = IdempotencyState::parse(
            &row.try_get::<String, _>("state")
                .map_err(DomainError::internal)?,
        )?;
        if state == IdempotencyState::Completed {
            transaction.commit().await.map_err(DomainError::internal)?;
            return Ok(true);
        }
        let stored_token: Option<String> =
            row.try_get("owner_token").map_err(DomainError::internal)?;
        if stored_token.as_deref() != Some(operation_token) {
            return Ok(false);
        }
        let paste_id: Option<String> = row.try_get("paste_id").map_err(DomainError::internal)?;
        let Some(paste_id) = paste_id else {
            return Ok(false);
        };
        let expected: i64 = row
            .try_get("expected_attachment_count")
            .map_err(DomainError::internal)?;
        let actual: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM attachments WHERE paste_id=$1")
            .bind(&paste_id)
            .fetch_one(&mut *transaction)
            .await
            .map_err(DomainError::internal)?;
        if actual != expected {
            return Ok(false);
        }
        sqlx::query("UPDATE pastes SET creation_state='complete' WHERE id=$1 AND owner_id=$2")
            .bind(&paste_id)
            .bind(owner)
            .execute(&mut *transaction)
            .await
            .map_err(DomainError::internal)?;
        sqlx::query(
            "UPDATE idempotency_records SET state='completed',owner_token=NULL,expires_at=$3
             WHERE user_id=$1 AND operation='create_paste' AND key_hash=$2",
        )
        .bind(owner)
        .bind(hash_token(key))
        .bind(unix_timestamp() + 86400)
        .execute(&mut *transaction)
        .await
        .map_err(DomainError::internal)?;
        transaction.commit().await.map_err(DomainError::internal)?;
        Ok(true)
    }

    pub async fn complete_pending_creation(
        &self,
        principal: &Principal,
        id: &str,
    ) -> DomainResult<Paste> {
        let owner = principal
            .user_id()
            .ok_or_else(|| DomainError::forbidden("Authentication required"))?;
        let changed = sqlx::query(
            "UPDATE pastes SET creation_state='complete'
             WHERE id=$1 AND owner_id=$2 AND creation_state='pending'",
        )
        .bind(id)
        .bind(owner)
        .execute(self.storage.pool())
        .await
        .map_err(DomainError::internal)?
        .rows_affected();
        if changed != 1 {
            return Err(DomainError::internal("Pending paste completion failed"));
        }
        self.find_paste(id)
            .await?
            .ok_or_else(|| DomainError::internal("Completed paste is unavailable"))
    }

    pub async fn rollback_pending_creation(
        &self,
        principal: &Principal,
        id: &str,
    ) -> DomainResult<bool> {
        let owner = principal
            .user_id()
            .ok_or_else(|| DomainError::forbidden("Authentication required"))?;
        sqlx::query("DELETE FROM pastes WHERE id=$1 AND owner_id=$2 AND creation_state='pending'")
            .bind(id)
            .bind(owner)
            .execute(self.storage.pool())
            .await
            .map(|result| result.rows_affected() == 1)
            .map_err(DomainError::internal)
    }

    pub async fn rollback_create_idempotency(
        &self,
        principal: &Principal,
        key: &str,
        operation_token: &str,
    ) -> DomainResult<bool> {
        let owner = principal
            .user_id()
            .ok_or_else(|| DomainError::forbidden("Authentication required"))?;
        let _guard = self.storage.lock_writes().await;
        let mut tx = self
            .storage
            .pool()
            .begin()
            .await
            .map_err(DomainError::internal)?;
        let paste_id: Option<String> = sqlx::query_scalar(
            "SELECT paste_id FROM idempotency_records
             WHERE user_id=$1 AND operation='create_paste' AND key_hash=$2
               AND state='pending' AND owner_token=$3",
        )
        .bind(owner)
        .bind(hash_token(key))
        .bind(operation_token)
        .fetch_optional(&mut *tx)
        .await
        .map_err(DomainError::internal)?;
        let Some(paste_id) = paste_id else {
            return Ok(false);
        };
        sqlx::query(
            "DELETE FROM idempotency_records
             WHERE user_id=$1 AND operation='create_paste' AND key_hash=$2 AND owner_token=$3",
        )
        .bind(owner)
        .bind(hash_token(key))
        .bind(operation_token)
        .execute(&mut *tx)
        .await
        .map_err(DomainError::internal)?;
        sqlx::query("DELETE FROM pastes WHERE id=$1 AND owner_id=$2")
            .bind(&paste_id)
            .bind(owner)
            .execute(&mut *tx)
            .await
            .map_err(DomainError::internal)?;
        tx.commit().await.map_err(DomainError::internal)?;
        Ok(true)
    }
}
