use super::{
    CreationOwnership, DomainError, DomainResult, NewAttachment, Paste, PasteCreation, PasteInput,
    PasteService, Principal,
};
use crate::attachment_storage::StagedUpload;

impl PasteService {
    /// Only a pending owner may mutate a creation. A completed retry returns
    /// today's resource, even if the owner has since removed files.
    pub(crate) async fn publish_paste(
        &self,
        principal: &Principal,
        input: &PasteInput,
        key: Option<&str>,
        fingerprint: &str,
        files: &mut [StagedUpload],
    ) -> DomainResult<(Paste, bool)> {
        let (paste, ownership) = match self
            .create_paste_idempotent(principal, input, key, fingerprint, files.len())
            .await?
        {
            PasteCreation::Complete(paste) => return Ok((paste, false)),
            PasteCreation::Replayed(paste) => return Ok((paste, true)),
            PasteCreation::Pending { paste, ownership } => (paste, ownership),
        };
        if let Err(error) = self.attach_pending_files(principal, &paste.id, files).await {
            let rollback = match &ownership {
                CreationOwnership::Idempotent { key, token } => self
                    .rollback_create_idempotency(principal, key, token)
                    .await
                    .map(|_| ()),
                CreationOwnership::Unkeyed => self
                    .rollback_pending_creation(principal, &paste.id)
                    .await
                    .map(|_| ()),
            };
            if let Err(failure) = rollback {
                log::error!("Pending paste rollback failed: {failure}");
            }
            return Err(error);
        }
        let published = match ownership {
            CreationOwnership::Idempotent { key, token } => {
                if !self
                    .complete_create_idempotency(principal, &key, &token)
                    .await?
                {
                    return Err(DomainError::internal(
                        "Paste creation operation ownership was lost",
                    ));
                }
                self.get_paste(principal, &paste.id)
                    .await?
                    .ok_or_else(|| DomainError::internal("Completed paste is unavailable"))?
            }
            CreationOwnership::Unkeyed => {
                self.complete_pending_creation(principal, &paste.id).await?
            }
        };
        Ok((published, false))
    }

    async fn attach_pending_files(
        &self,
        principal: &Principal,
        id: &str,
        files: &mut [StagedUpload],
    ) -> DomainResult<()> {
        StagedUpload::promote_all(files, &self.storage.data_dir, id)
            .await
            .map_err(DomainError::internal)?;
        let inputs = files
            .iter()
            .map(|file| NewAttachment {
                filename: file.filename.clone(),
                storage_key: file.storage_key.clone(),
                size_bytes: file.size_bytes,
            })
            .collect::<Vec<_>>();
        self.add_creation_attachments(principal, id, &inputs)
            .await?;
        for file in files {
            file.commit().map_err(DomainError::internal)?;
        }
        Ok(())
    }
}
