use super::*;
use crate::pastes::Page;

#[derive(Default)]
pub struct Filter {
    pub owner: Option<i64>,
    pub folder_id: Option<i64>,
    pub unfiled: bool,
    pub search: String,
    pub kind: Option<String>,
    pub visibility: Option<String>,
    pub expiration: Option<String>,
    pub min_bytes: Option<i64>,
    pub max_bytes: Option<i64>,
    pub after: Option<i64>,
    pub before: Option<i64>,
    pub sort: Option<String>,
    pub page: u32,
    pub page_size: u32,
}
pub async fn list(
    db: &Database,
    p: &Principal,
    admin: bool,
    f: Filter,
) -> DomainResult<Page<Upload>> {
    let owner = if admin && p.can("upload:manage") {
        f.owner
    } else if admin || f.owner.is_some() {
        return Err(DomainError::forbidden("Administrator required"));
    } else {
        Some(account(p, "upload:list")?)
    };
    if (admin && (f.folder_id.is_some() || f.unfiled))
        || (f.unfiled && f.folder_id.is_some())
        || f.folder_id.is_some_and(|id| id < 1)
    {
        return Err(DomainError::validation("Invalid upload folder filter"));
    }
    if let Some(owner) = owner {
        db.upload_folders().validate(owner, f.folder_id).await?;
    }
    let order = match f.sort.as_deref().unwrap_or("newest") {
        "newest" => "created_at DESC",
        "oldest" => "created_at ASC",
        "largest" => "size_bytes DESC",
        "smallest" => "size_bytes ASC",
        "name" => "lower(filename) ASC",
        _ => return Err(DomainError::validation("Unknown upload sort")),
    };
    if !matches!(f.kind.as_deref(), None | Some("image" | "file"))
        || !matches!(f.visibility.as_deref(), None | Some("unlisted" | "private"))
        || !matches!(f.expiration.as_deref(), None | Some("never" | "scheduled"))
        || f.min_bytes.unwrap_or(0) < 0
        || f.max_bytes.unwrap_or(0) < 0
        || f.page == 0
        || !(1..=100).contains(&f.page_size)
    {
        return Err(DomainError::validation("Invalid upload filter"));
    }
    let search = crate::database::literal_like_pattern(&f.search);
    let clause = r" FROM uploads WHERE (expires_at IS NULL OR expires_at>$1)
 AND (CAST($2 AS BIGINT) IS NULL OR owner_id=$2)
 AND (lower(title) LIKE lower($3) ESCAPE '\' OR lower(filename) LIKE lower($3) ESCAPE '\' OR id LIKE $3)
 AND (CAST($4 AS TEXT) IS NULL OR kind=$4)
 AND (CAST($5 AS TEXT) IS NULL OR visibility=$5)
 AND (CAST($6 AS TEXT) IS NULL OR ($6='never' AND expires_at IS NULL) OR ($6='scheduled' AND expires_at IS NOT NULL))
 AND (CAST($7 AS BIGINT) IS NULL OR size_bytes>=$7) AND (CAST($8 AS BIGINT) IS NULL OR size_bytes<=$8)
 AND (CAST($9 AS BIGINT) IS NULL OR created_at>=$9) AND (CAST($10 AS BIGINT) IS NULL OR created_at<$10)
 AND (CAST($11 AS BIGINT) IS NULL OR folder_id=$11)
 AND ($12=0 OR folder_id IS NULL)";
    let now = unix_timestamp();
    let bind = || {
        use sqlx::Arguments;
        let mut args = sqlx::any::AnyArguments::default();
        args.add(now).map_err(DomainError::internal)?;
        args.add(owner).map_err(DomainError::internal)?;
        args.add(search.clone()).map_err(DomainError::internal)?;
        for v in [&f.kind, &f.visibility, &f.expiration] {
            args.add(v.clone()).map_err(DomainError::internal)?;
        }
        for v in [f.min_bytes, f.max_bytes, f.after, f.before, f.folder_id] {
            args.add(v).map_err(DomainError::internal)?;
        }
        args.add(i64::from(f.unfiled))
            .map_err(DomainError::internal)?;
        Ok::<_, DomainError>(args)
    };
    let total_items = sqlx::query_scalar_with(
        sqlx::AssertSqlSafe(format!("SELECT count(*){clause}")),
        bind()?,
    )
    .fetch_one(db.pool())
    .await?;
    let items = sqlx::query_as_with(
        sqlx::AssertSqlSafe(format!(
            "SELECT uploads.*, (SELECT username FROM users WHERE users.id=uploads.owner_id) AS owner_username{clause} ORDER BY {order},id LIMIT $13 OFFSET $14"
        )),
        bind()?,
    )
    .bind(i64::from(f.page_size))
    .bind(i64::from(f.page - 1) * i64::from(f.page_size))
    .fetch_all(db.pool())
    .await?;
    Ok(Page {
        items,
        total_items,
        page: f.page,
        page_size: f.page_size,
    })
}
