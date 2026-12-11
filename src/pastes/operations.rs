use super::lifecycle::{CreationState, IdempotencyState, ReadCapabilityExpiry, ReadTransition};
use super::{CreationOwnership, PasteCreation};
use crate::crypto::sha256_hex;
use crate::database::Database;
use sqlx::{Any, Executor};
use uuid::Uuid;

use super::model::{Attachment, Page, Paste, PasteInput, PasteQuery, PasteRead};
use super::render_markdown;
use super::validation::{authorize_owner, can_read, validate_input, validate_paste_query};
use super::{DomainError, DomainResult};
use crate::time::unix_timestamp;

#[derive(Clone)]
pub struct PasteService {
    pub storage: Database,
}

use super::authorization::Principal;

impl PasteService {
    pub fn new(storage: Database) -> Self {
        Self { storage }
    }

    pub async fn list_pastes(
        &self,
        principal: &Principal,
        query: &PasteQuery,
        admin: bool,
    ) -> DomainResult<Page<Paste>> {
        validate_paste_query(query)?;
        let page = query.page.unwrap_or(1).max(1);
        let page_size = query
            .page_size
            .unwrap_or(crate::limits::DEFAULT_PAGE_SIZE)
            .clamp(1, crate::limits::MAX_PAGE_SIZE);
        let offset = i64::from(page - 1).saturating_mul(i64::from(page_size));
        let now = unix_timestamp();
        let user_id = principal.user_id();
        let owner_can_read = matches!(principal, Principal::Session(_))
            || matches!(principal, Principal::ApiKey(key) if key.has_scope("paste:read"));
        let preview_content = "($20=1 OR ((visibility<>'private' OR (owner_id=$2 AND $21=1))
            AND (read_limit IS NULL OR (owner_id=$2 AND $21=1))))";
        let search = crate::database::literal_like_pattern(query.search.as_deref().unwrap_or(""));
        let visibility = query.visibility.as_deref();
        let content_kind = query.content_kind.as_deref();
        let language = query.language.as_deref();
        let has_attachments = query.has_attachments.map(i64::from);
        let expiration = query
            .expiration
            .as_deref()
            .map(|value| i64::from(value == "scheduled"));
        let limited = query
            .read_limit
            .as_deref()
            .map(|value| i64::from(value == "limited"));
        let owner = if query.mine.unwrap_or(false) {
            user_id
        } else {
            query.owner_id
        };
        if let Some(folder_id) = query.folder_id {
            let owner = user_id
                .ok_or_else(|| DomainError::validation("Folder filters require an owner"))?;
            if self.folder_by_id(owner, folder_id).await?.is_none() {
                return Err(DomainError::not_found("Folder not found"));
            }
        }
        let folder_id = query.folder_id;
        let unfiled = query.unfiled.map(i64::from);
        let text_size = if self.storage.kind() == crate::database::DatabaseKind::Postgres {
            "CAST(octet_length(content) AS BIGINT)"
        } else {
            "length(CAST(content AS BLOB))"
        };
        let total_size = format!(
            "CAST(({text_size} + COALESCE((SELECT sum(size_bytes) FROM attachments size_files \
             WHERE size_files.paste_id=pastes.id),0)) AS BIGINT)"
        );
        let order = match query.sort.as_deref().unwrap_or("created") {
            "modified" => "COALESCE(modified_at,created_at)",
            "title" => "lower(title)",
            "reads" => "read_count",
            "expires" => "CASE WHEN expires_at IS NULL THEN 1 ELSE 0 END ASC, expires_at",
            "size" => total_size.as_str(),
            _ => "created_at",
        };
        let direction = if query.direction.as_deref() == Some("asc") {
            "ASC"
        } else {
            "DESC"
        };
        let filter = format!(
            "creation_state='complete' AND consumed_at IS NULL
             AND (($1=1) OR (($2 IS NULL AND visibility='public') OR
              ($2 IS NOT NULL AND (visibility='public' OR owner_id=$2))))
             AND ($3 IS NULL OR visibility=$3)
             AND ($4 IS NULL OR owner_id=$4)
             AND (expires_at IS NULL OR expires_at>$5)
             AND (lower(title) LIKE lower($6) ESCAPE '\\' OR ({preview_content} AND lower(content) LIKE lower($6) ESCAPE '\\')
                  OR lower(id) LIKE lower($6) ESCAPE '\\' OR lower(language) LIKE lower($6) ESCAPE '\\'
                  OR lower(content_kind) LIKE lower($6) ESCAPE '\\'
                  OR EXISTS(SELECT 1 FROM attachments search_files
                            WHERE search_files.paste_id=pastes.id
                              AND lower(search_files.filename) LIKE lower($6) ESCAPE '\\')
                  OR ($1=1 AND EXISTS(SELECT 1 FROM users search_owner
                                     WHERE search_owner.id=pastes.owner_id
                                       AND lower(search_owner.username) LIKE lower($6) ESCAPE '\\')))
             AND ($7 IS NULL OR content_kind=$7)
             AND ($8 IS NULL OR language=$8)
             AND ($9 IS NULL OR ($9=1 AND EXISTS(SELECT 1 FROM attachments filter_files
                                                 WHERE filter_files.paste_id=pastes.id))
                              OR ($9=0 AND NOT EXISTS(SELECT 1 FROM attachments filter_files
                                                     WHERE filter_files.paste_id=pastes.id)))
             AND ($10 IS NULL OR created_at>=$10)
             AND ($11 IS NULL OR created_at<=$11)
             AND ($12 IS NULL OR ($12=0 AND expires_at IS NULL)
                               OR ($12=1 AND expires_at IS NOT NULL))
             AND ($13 IS NULL OR read_count>=$13)
             AND ($14 IS NULL OR read_count<=$14)
             AND ($15 IS NULL OR ($15=0 AND read_limit IS NULL)
                               OR ($15=1 AND read_limit IS NOT NULL))
             AND ($16 IS NULL OR {total_size}>=$16)
             AND ($17 IS NULL OR {total_size}<=$17)
             AND ($18 IS NULL OR folder_id=$18)
             AND ($19 IS NULL OR ($19=1 AND folder_id IS NULL))"
        );
        let total = sqlx::query_scalar::<_, i64>(sqlx::AssertSqlSafe(format!(
            "SELECT count(*) FROM pastes WHERE {filter}"
        )))
        .bind(i64::from(admin))
        .bind(user_id)
        .bind(visibility)
        .bind(owner)
        .bind(now)
        .bind(&search)
        .bind(content_kind)
        .bind(language)
        .bind(has_attachments)
        .bind(query.created_after)
        .bind(query.created_before)
        .bind(expiration)
        .bind(query.min_reads)
        .bind(query.max_reads)
        .bind(limited)
        .bind(query.min_size_bytes)
        .bind(query.max_size_bytes)
        .bind(folder_id)
        .bind(unfiled)
        .bind(i64::from(principal.can("paste:manage")))
        .bind(i64::from(owner_can_read))
        .fetch_one(self.storage.pool());
        let items = sqlx::query_as::<_, Paste>(sqlx::AssertSqlSafe(format!(
            "SELECT id,owner_id,folder_id,title,CASE WHEN {preview_content} THEN substr(content,1,500) ELSE '' END AS content,
                    CASE WHEN $1=1 THEN (SELECT username FROM users WHERE users.id=pastes.owner_id)
                         ELSE NULL END AS owner_username,
                    content_kind,language,visibility,created_at,updated_at,modified_at,revision,consumed_at,
                    expires_at,last_read_at,read_count,read_limit,
                    (SELECT count(*) FROM attachments summary_files
                     WHERE summary_files.paste_id=pastes.id) AS attachment_count,
                    CASE WHEN trim(content)='' THEN
                      (SELECT filename FROM attachments summary_first_file
                       WHERE summary_first_file.paste_id=pastes.id
                       ORDER BY sort_order,id LIMIT 1)
                    ELSE NULL END AS attachment_only_filename,
                    {total_size} AS size_bytes
             FROM pastes WHERE {filter} ORDER BY {order} {direction},id ASC LIMIT $22 OFFSET $23"
        )))
        .bind(i64::from(admin))
        .bind(user_id)
        .bind(visibility)
        .bind(owner)
        .bind(now)
        .bind(&search)
        .bind(content_kind)
        .bind(language)
        .bind(has_attachments)
        .bind(query.created_after)
        .bind(query.created_before)
        .bind(expiration)
        .bind(query.min_reads)
        .bind(query.max_reads)
        .bind(limited)
        .bind(query.min_size_bytes)
        .bind(query.max_size_bytes)
        .bind(folder_id)
        .bind(unfiled)
        .bind(i64::from(principal.can("paste:manage")))
        .bind(i64::from(owner_can_read))
        .bind(i64::from(page_size))
        .bind(offset)
        .fetch_all(self.storage.pool());
        let (total, items) = futures::try_join!(total, items).map_err(DomainError::internal)?;
        Ok(Page {
            items: items
                .into_iter()
                .map(|paste| redact_folder(principal, paste, admin))
                .collect(),
            page,
            page_size,
            total_items: total,
        })
    }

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

    async fn find_paste_record(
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

    pub async fn ensure_can_update(&self, principal: &Principal, id: &str) -> DomainResult<Paste> {
        let paste = self
            .find_paste(id)
            .await?
            .ok_or_else(|| DomainError::not_found("Paste not found"))?;
        authorize_owner(principal, &paste, "paste:write")?;
        Ok(paste)
    }

    pub async fn ensure_can_delete(&self, principal: &Principal, id: &str) -> DomainResult<Paste> {
        let paste = self
            .find_paste(id)
            .await?
            .ok_or_else(|| DomainError::not_found("Paste not found"))?;
        authorize_owner(principal, &paste, "paste:delete")?;
        Ok(paste)
    }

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
        let (content, _) =
            normalized_content(content_kind, input.content.as_deref().unwrap_or(""))?;
        let id = Uuid::new_v4().simple().to_string()[..24].to_string();
        let folder_id = input.folder_id.flatten();
        self.validate_folder_owner(owner, folder_id).await?;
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
        let content_kind = input.content_kind.as_deref().unwrap_or("text");
        let (content, _) =
            normalized_content(content_kind, input.content.as_deref().unwrap_or(""))?;
        let folder_id = input.folder_id.flatten();
        self.validate_folder_owner(owner, folder_id).await?;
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

    pub async fn update_paste(
        &self,
        principal: &Principal,
        id: &str,
        input: &PasteInput,
        expected_revision: Option<i64>,
    ) -> DomainResult<Option<Paste>> {
        let _write_guard = self.storage.lock_writes().await;
        let now = unix_timestamp();
        validate_input(input, now)?;
        let current = match self.find_paste(id).await? {
            Some(value) => value,
            None => return Ok(None),
        };
        authorize_owner(principal, &current, "paste:write")?;
        let folder_id = if let Some(folder) = input.folder_id {
            if !principal.owns_paste(current.owner_id) {
                return Err(DomainError::forbidden(
                    "Folder organization is private to the paste owner",
                ));
            }
            self.validate_folder_owner(current.owner_id.unwrap_or_default(), folder)
                .await?;
            folder
        } else {
            current.folder_id
        };
        let content_kind = input
            .content_kind
            .as_deref()
            .unwrap_or(&current.content_kind);
        let requested_content = input.content.as_deref().unwrap_or(&current.content);
        let (content, _) = normalized_content(content_kind, requested_content)?;
        let language = if content_kind == "text" {
            input.language.as_deref().unwrap_or(&current.language)
        } else {
            "plaintext"
        };
        let mut tx = self
            .storage
            .pool()
            .begin()
            .await
            .map_err(DomainError::internal)?;
        let result = sqlx::query(
            "UPDATE pastes SET title=coalesce($2,title),content=$3,
             content_kind=$4,language=$5,visibility=coalesce($6,visibility),
             expires_at=CASE WHEN $7=1 THEN $8 ELSE expires_at END,
             read_limit=CASE WHEN $9=1 THEN $10 ELSE read_limit END,
             folder_id=$11,updated_at=$12,modified_at=$12,revision=revision+1
             WHERE id=$1 AND ($13 IS NULL OR revision=$13)",
        )
        .bind(id)
        .bind(input.title.as_deref().map(str::trim))
        .bind(content)
        .bind(content_kind)
        .bind(language)
        .bind(input.visibility.as_deref())
        .bind(i64::from(input.expires_at.is_some()))
        .bind(input.expires_at.flatten())
        .bind(i64::from(input.read_limit.is_some()))
        .bind(input.read_limit.flatten())
        .bind(folder_id)
        .bind(now)
        .bind(expected_revision)
        .execute(&mut *tx)
        .await
        .map_err(DomainError::internal)?;
        if result.rows_affected() == 0 {
            return Err(DomainError::precondition("Paste revision changed"));
        }
        revoke_read_capabilities(&mut tx, id).await?;
        tx.commit().await.map_err(DomainError::internal)?;
        Ok(self
            .find_paste(id)
            .await?
            .map(|paste| redact_folder(principal, paste, false)))
    }

    async fn load_attachments(&self, paste_id: &str) -> DomainResult<Vec<Attachment>> {
        load_attachments_from(self.storage.pool(), paste_id).await
    }
}

pub(super) async fn revoke_read_capabilities(
    tx: &mut sqlx::Transaction<'_, Any>,
    paste_id: &str,
) -> DomainResult<()> {
    for statement in [
        "DELETE FROM paste_read_grants WHERE paste_id=$1",
        "DELETE FROM paste_read_receipts WHERE paste_id=$1",
    ] {
        sqlx::query(statement)
            .bind(paste_id)
            .execute(&mut **tx)
            .await
            .map_err(DomainError::internal)?;
    }
    Ok(())
}

fn redact_folder(principal: &Principal, mut paste: Paste, administrative: bool) -> Paste {
    if administrative || !principal.owns_paste(paste.owner_id) {
        paste.folder_id = None;
    }
    paste
}

fn normalized_content(content_kind: &str, content: &str) -> DomainResult<(String, Option<String>)> {
    if content_kind == "markdown" {
        render_markdown(content).map_err(|error| {
            DomainError::unprocessable(
                "invalid_paste",
                format!("Markdown content is invalid: {error}"),
            )
        })?;
        Ok((content.to_string(), None))
    } else {
        Ok((content.to_string(), None))
    }
}

fn hash_token(token: &str) -> String {
    sha256_hex(token)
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

#[cfg(test)]
mod tests {
    use super::{Attachment, Paste, Principal};
    use crate::accounts::api_keys::ApiKey;
    use crate::accounts::{SessionUser, User};
    use crate::pastes::validation::can_read;
    use crate::pastes::Permission;

    #[test]
    fn owner_permissions_are_a_strict_session_only_superset() {
        let session = |is_owner| {
            Principal::Session(SessionUser {
                user: User {
                    id: 1,
                    username: "operator".into(),
                    role: "admin".into(),
                    is_owner,
                    enabled: true,
                    password_change_required: false,
                },
                csrf_token: "csrf".into(),
                reauthenticated_at: None,
            })
        };
        assert!(session(false).allows(Permission::ManageUsers));
        assert!(!session(false).allows(Permission::ConfigureInstance));
        assert!(session(true).allows(Permission::ManageUsers));
        assert!(session(true).allows(Permission::ConfigureInstance));
        let key = Principal::ApiKey(ApiKey {
            owner_username: None,
            id: 1,
            user_id: Some(1),
            name: "admin".into(),
            token_prefix: "key".into(),
            scopes: vec!["user:manage".into(), "instance:configure".into()],
            created_at: 0,
            last_used_at: None,
            enabled: true,
        });
        assert!(key.allows(Permission::ManageUsers));
        assert!(!key.allows(Permission::ConfigureInstance));
    }

    fn owner_paste() -> Paste {
        Paste {
            id: "example".to_string(),
            owner_id: Some(7),
            owner_username: None,
            folder_id: None,
            title: String::new(),
            content: "secret".to_string(),
            content_kind: "text".to_string(),
            language: "plaintext".to_string(),
            visibility: "private".to_string(),
            created_at: 0,
            updated_at: 0,
            modified_at: None,
            revision: 1,
            consumed_at: None,
            expires_at: None,
            last_read_at: None,
            read_count: 0,
            read_limit: None,
            attachment_count: 0,
            attachment_only_filename: None,
            size_bytes: 0,
            attachments: Vec::<Attachment>::new(),
        }
    }

    fn key(scopes: &str) -> Principal {
        Principal::ApiKey(ApiKey {
            owner_username: None,
            id: 1,
            user_id: Some(7),
            name: "test".to_string(),
            token_prefix: "prefix".to_string(),
            scopes: scopes.split(',').map(str::to_string).collect(),
            created_at: 0,
            last_used_at: None,
            enabled: true,
        })
    }

    #[test]
    fn missing_owner_ids_do_not_confer_ownership() {
        let mut paste = owner_paste();
        paste.owner_id = None;
        for scope in ["paste:read", "paste:write", "paste:delete"] {
            let Principal::ApiKey(mut api_key) = key(scope) else {
                unreachable!()
            };
            api_key.user_id = None;
            let principal = Principal::ApiKey(api_key);
            assert!(!principal.owns_paste(None));
            assert!(!can_read(&principal, &paste));
            assert!(!principal.can_bypass_read_limit(None));
            assert!(super::authorize_owner(&principal, &paste, scope).is_err());
        }
        assert!(can_read(&key("paste:manage"), &paste));
    }

    #[test]
    fn private_paste_reads_require_read_scope_for_api_keys() {
        let paste = owner_paste();
        assert!(!can_read(&key("paste:write"), &paste));
        assert!(!can_read(&key("paste:delete"), &paste));
        assert!(can_read(&key("paste:read"), &paste));
        assert!(can_read(&key("paste:manage"), &paste));
    }

    #[test]
    fn read_limit_bypass_requires_an_explicit_read_or_management_scope() {
        assert!(!key("paste:write").can_bypass_read_limit(Some(7)));
        assert!(!key("paste:delete").can_bypass_read_limit(Some(7)));
        assert!(key("paste:read").can_bypass_read_limit(Some(7)));
        assert!(key("paste:manage").can_bypass_read_limit(Some(7)));
        assert!(!key("paste:read").can_bypass_read_limit(Some(8)));
    }
}
