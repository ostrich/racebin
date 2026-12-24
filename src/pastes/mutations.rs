use super::{
    reading::redact_folder,
    validation::{authorize_owner, validate_input, validated_content},
    Paste, PasteInput,
};
use super::{DomainError, DomainResult, PasteService, Principal};
use crate::time::unix_timestamp;
use sqlx::Any;
impl PasteService {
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

    pub async fn update_paste(
        &self,
        principal: &Principal,
        id: &str,
        input: &PasteInput,
        expected_revision: Option<i64>,
    ) -> DomainResult<Option<Paste>> {
        let prepared = input
            .content_kind
            .as_deref()
            .zip(input.content.as_deref())
            .map(|(kind, body)| validated_content(kind, body))
            .transpose()?;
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
            self.storage
                .paste_folders()
                .validate(current.owner_id.unwrap_or_default(), folder)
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
        let content = match prepared {
            Some(content) => content,
            None if input.content.is_none() && input.content_kind.is_none() => {
                current.content.as_str()
            }
            None => validated_content(content_kind, requested_content)?,
        };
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
