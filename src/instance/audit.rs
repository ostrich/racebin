mod write;

pub use write::{changes, Action, Actor, Event};

use crate::accounts::api_keys::ApiKey;
use crate::database::Database;
use crate::domain_error::{DomainError, DomainResult};
use crate::pastes::{Page, Principal};
use crate::time::unix_timestamp;

#[derive(Clone, Debug, sqlx::FromRow)]
pub struct AuditEvent {
    pub id: i64,
    pub actor_user_id: Option<i64>,
    pub client_ip: Option<String>,
    pub actor_key_name: Option<String>,
    pub method: Option<String>,
    pub affected_user_id: Option<i64>,
    pub group_id: Option<String>,
    pub actor_username: String,
    pub actor_api_key_id: Option<i64>,
    pub action: String,
    pub target_type: String,
    pub target_id: Option<String>,
    pub target_label: Option<String>,
    pub details: String,
    pub created_at: i64,
}

#[derive(Default)]
pub struct Filters<'a> {
    pub search: &'a str,
    pub actor: &'a str,
    pub affected: &'a str,
    pub involving: &'a str,
    pub action: &'a str,
    pub category: &'a str,
    pub method: &'a str,
    pub outcome: &'a str,
    pub after: Option<i64>,
    pub before: Option<i64>,
}

pub async fn list_page(
    repo: &Database,
    filters: Filters<'_>,
    page: u32,
    page_size: u32,
) -> DomainResult<Page<AuditEvent>> {
    let term = filters.search.trim().to_lowercase();
    let pattern = if term.is_empty() {
        String::new()
    } else {
        crate::database::literal_like_pattern(&term)
    };
    // Only compile-time action IDs enter SQL. User input is always bound.
    let synonyms = Action::LABELS
        .iter()
        .filter(|(_, label)| !term.is_empty() && label.to_lowercase().contains(&term))
        .map(|(id, _)| format!(" OR a.action='{id}'"))
        .collect::<String>();
    let condition = format!(
        r" FROM audit_events a LEFT JOIN users u ON a.affected_user_id=u.id
        WHERE ($1='' OR LOWER(a.actor_username) LIKE $1 ESCAPE '\' OR LOWER(a.action) LIKE $1 ESCAPE '\'
        OR LOWER(a.target_type) LIKE $1 ESCAPE '\' OR LOWER(a.target_label) LIKE $1 ESCAPE '\'
        OR LOWER(a.target_id) LIKE $1 ESCAPE '\' OR LOWER(a.actor_key_name) LIKE $1 ESCAPE '\'
        OR LOWER(u.username) LIKE $1 ESCAPE '\' OR a.client_ip LIKE $1 ESCAPE '\' OR a.group_id LIKE $1 ESCAPE '\'{synonyms})
        AND ($2='' OR LOWER(a.actor_username)=LOWER($2))
        AND ($3='' OR LOWER(CASE WHEN a.target_type='user' THEN a.target_label ELSE u.username END)=LOWER($3))
        AND ($4='' OR LOWER(a.actor_username)=LOWER($4) OR LOWER(u.username)=LOWER($4)
            OR (a.target_type='user' AND LOWER(a.target_label)=LOWER($4)))
        AND ($5='' OR a.action=$5)
        AND ($6='' OR CASE WHEN a.action LIKE 'auth.%' THEN 'authentication'
            WHEN a.target_type IN ('paste','upload') THEN 'content' ELSE a.target_type END=$6)
        AND ($7='' OR a.method=$7)
        AND ($8='' OR CASE WHEN a.action='auth.login_failed' THEN 'failure' ELSE 'success' END=$8)
        AND a.created_at >= $9 AND a.created_at < $10"
    );
    let bind = |sql: String| {
        sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(pattern.clone())
            .bind(filters.actor)
            .bind(filters.affected)
            .bind(filters.involving)
            .bind(filters.action)
            .bind(filters.category)
            .bind(filters.method)
            .bind(filters.outcome)
            .bind(filters.after.unwrap_or(0))
            .bind(filters.before.unwrap_or(i64::MAX))
    };
    let count = format!("SELECT COUNT(*){condition}");
    let select =
        format!("SELECT a.*{condition} ORDER BY a.created_at DESC,a.id DESC LIMIT $11 OFFSET $12");
    let total_items = bind(count)
        .try_map(|row| sqlx::Row::try_get(&row, 0))
        .fetch_one(repo.pool());
    let items = bind(select)
        .bind(i64::from(page_size))
        .bind(i64::from(page.saturating_sub(1)) * i64::from(page_size))
        .try_map(|row| sqlx::FromRow::from_row(&row))
        .fetch_all(repo.pool());
    let (total_items, items) = futures::try_join!(total_items, items).map_err(DomainError::from)?;
    Ok(Page {
        items,
        page,
        page_size,
        total_items,
    })
}

/// Never retain an arbitrary login string (it may even be a misplaced password).
pub async fn failed_login(repo: &Database, username: &str, client: String) {
    let id = match sqlx::query_scalar::<_, i64>("SELECT id FROM users WHERE username=$1")
        .bind(username)
        .fetch_optional(repo.pool())
        .await
    {
        Ok(id) => id,
        Err(e) => {
            log::error!("Failed to resolve login audit target: {e}");
            None
        }
    };
    let event = match id {
        Some(id) => Event::user(Action::FailedLogin, id),
        None => Event::new(Action::FailedLogin),
    };
    event.record(repo, &Actor::browser(None, client)).await;
}
