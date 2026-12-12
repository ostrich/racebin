use super::administration::require_manageable_target;
use super::*;

#[derive(sqlx::FromRow)]
pub struct ActiveSession {
    pub id: i64,
    pub created_at: i64,
    pub last_used_at: i64,
    pub expires_at: i64,
    pub login_ip: Option<String>,
    pub client_label: Option<String>,
}

pub async fn active_sessions(
    repo: &Database,
    user: i64,
    authority: AdminTargetAuthority,
) -> DomainResult<Vec<ActiveSession>> {
    let mut tx = repo.pool().begin().await?;
    require_manageable_target(repo, &mut tx, user, authority).await?;
    // Creation caps the active set at twenty. Paginate the same snapshot as the count.
    let rows=sqlx::query_as("SELECT id,created_at,last_used_at,expires_at,login_ip,client_label FROM sessions WHERE user_id=$1 AND expires_at>$2 ORDER BY last_used_at DESC,id DESC")
 .bind(user).bind(unix_timestamp()).fetch_all(&mut *tx).await?;
    tx.commit().await?;
    Ok(rows)
}
pub async fn revoke_session(
    repo: &Database,
    user: i64,
    id: i64,
    authority: AdminTargetAuthority,
) -> DomainResult<()> {
    let _guard = repo.lock_writes().await;
    let mut tx = repo.pool().begin().await?;
    require_manageable_target(repo, &mut tx, user, authority).await?;
    if sqlx::query("DELETE FROM sessions WHERE user_id=$1 AND id=$2 AND expires_at>$3")
        .bind(user)
        .bind(id)
        .bind(unix_timestamp())
        .execute(&mut *tx)
        .await?
        .rows_affected()
        == 0
    {
        return Err(DomainError::not_found("Session not found"));
    }
    tx.commit().await?;
    Ok(())
}
