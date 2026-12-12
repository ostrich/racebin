use super::{reading::redact_folder, validation::validate_paste_query, Page, Paste, PasteQuery};
use super::{DomainError, DomainResult, PasteService, Principal};
use crate::time::unix_timestamp;
impl PasteService {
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
        // Older pastes may store an alias instead of its canonical identifier.
        let language = query.language.as_deref().map(|value| {
            let names = match crate::languages::lookup(value) {
                Some(entry) => std::iter::once(entry.id.as_str())
                    .chain(entry.aliases.iter().map(String::as_str))
                    .collect::<Vec<_>>(),
                None => vec![value],
            };
            serde_json::to_string(&names).expect("language names serialize as strings")
        });
        let languages = if self.storage.kind() == crate::database::DatabaseKind::Postgres {
            "SELECT json_array_elements_text(CAST($8 AS json))"
        } else {
            "SELECT value FROM json_each($8)"
        };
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
             AND ($8 IS NULL OR language IN ({languages}))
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
        .bind(language.as_deref())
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
        .bind(language.as_deref())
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
}
