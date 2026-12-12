pub use crate::domain_error::{DomainError, DomainResult, ErrorKind};
mod api_keys;
mod attachments;
mod authorization;
mod creation;
mod folders;
mod lifecycle;
mod listing;
mod model;
mod mutations;
mod publication;
mod reading;
mod rich_text;
mod validation;

use crate::database::Database;
pub(crate) use api_keys::ApiKeyListOptions;
pub use authorization::{Permission, Principal, ADMIN_PERMISSIONS, OWNER_PERMISSIONS};
pub use lifecycle::{CreationOwnership, PasteCreation};
pub use model::{
    Attachment, Folder, FolderOverview, NewAttachment, Page, Paste, PasteInput, PasteQuery,
    PasteRead,
};
pub(crate) use rich_text::document_to_markdown;
pub use rich_text::{html_to_markdown, render_markdown, text_to_markdown, MarkdownOutput};
pub(crate) use validation::{can_preview_content, validate_paste_query};

#[derive(Clone)]
pub struct PasteService {
    pub storage: Database,
}

impl PasteService {
    pub fn new(storage: Database) -> Self {
        Self { storage }
    }
}
