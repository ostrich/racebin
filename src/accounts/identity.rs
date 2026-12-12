use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::Argon2;
use rand::{distr::Alphanumeric, RngExt};
use sqlx::any::AnyRow;
use sqlx::{FromRow, Row};
use std::sync::LazyLock;

use crate::crypto::sha256_hex;
use crate::database::Database;
use crate::domain_error::{DomainError, DomainResult};
use crate::time::unix_timestamp;

pub const SESSION_COOKIE: &str = "racebin_session";
pub const RECENT_AUTHENTICATION_SECONDS: i64 = 10 * 60;
static DUMMY_PASSWORD_HASH: LazyLock<String> =
    LazyLock::new(|| password_hash("racebin-dummy-password").expect("valid dummy password"));

#[derive(Clone, Debug)]
pub struct User {
    pub id: i64,
    pub username: String,
    pub role: String,
    pub is_owner: bool,
    pub enabled: bool,
    pub password_change_required: bool,
}

/// Proof of the exact credentials verified outside the database transaction.
/// Rechecked while locking the account before issuing a session or changing its password.
pub struct VerifiedUser {
    pub(super) user: User,
    pub(super) password_hash: String,
}

impl std::fmt::Debug for VerifiedUser {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("VerifiedUser")
            .field("user", &self.user)
            .finish_non_exhaustive()
    }
}

impl std::ops::Deref for VerifiedUser {
    type Target = User;

    fn deref(&self) -> &User {
        &self.user
    }
}

impl VerifiedUser {
    pub fn into_user(self) -> User {
        self.user
    }

    pub(super) async fn check(
        &self,
        repo: &Database,
        tx: &mut sqlx::Transaction<'_, sqlx::Any>,
    ) -> DomainResult<()> {
        let sql = if repo.kind() == crate::database::DatabaseKind::Postgres {
            "SELECT password_hash FROM users WHERE id=$1 AND enabled=1 FOR UPDATE"
        } else {
            "SELECT password_hash FROM users WHERE id=$1 AND enabled=1"
        };
        let current: Option<String> = sqlx::query_scalar(sql)
            .bind(self.id)
            .fetch_optional(&mut **tx)
            .await
            .map_err(DomainError::from)?;
        if current.as_deref() != Some(self.password_hash.as_str()) {
            return Err(DomainError::unauthorized(
                "invalid_credentials",
                "Account credentials changed; sign in again",
            ));
        }
        Ok(())
    }
}

#[derive(Clone, Debug)]
pub struct AdminUser {
    pub upload_count: i64,
    pub upload_bytes: i64,
    pub image_hosting: bool,
    pub file_hosting: bool,
    pub upload_quota_bytes: i64,
    pub id: i64,
    pub username: String,
    pub role: String,
    pub is_owner: bool,
    pub enabled: bool,
    pub password_change_required: bool,
    pub created_at: i64,
    pub last_login_at: Option<i64>,
    pub paste_count: i64,
    pub storage_bytes: i64,
    pub active_session_count: i64,
    pub api_key_count: i64,
    pub active_api_key_count: i64,
}

impl<'r> FromRow<'r, AnyRow> for AdminUser {
    fn from_row(row: &'r AnyRow) -> Result<Self, sqlx::Error> {
        Ok(Self {
            id: row.try_get("id")?,
            username: row.try_get("username")?,
            role: row.try_get("role")?,
            is_owner: row.try_get::<i64, _>("is_owner")? != 0,
            enabled: row.try_get::<i64, _>("enabled")? != 0,
            password_change_required: row.try_get::<i64, _>("password_change_required")? != 0,
            created_at: row.try_get("created_at")?,
            last_login_at: row.try_get("last_login_at")?,
            upload_count: row.try_get("upload_count")?,
            upload_bytes: row.try_get("upload_bytes")?,
            image_hosting: row.try_get::<i64, _>("image_hosting")? != 0,
            file_hosting: row.try_get::<i64, _>("file_hosting")? != 0,
            upload_quota_bytes: row.try_get("upload_quota_bytes")?,
            paste_count: row.try_get("paste_count")?,
            storage_bytes: row.try_get("storage_bytes")?,
            active_session_count: row.try_get("active_session_count")?,
            api_key_count: row.try_get("api_key_count")?,
            active_api_key_count: row.try_get("active_api_key_count")?,
        })
    }
}

impl<'r> FromRow<'r, AnyRow> for User {
    fn from_row(row: &'r AnyRow) -> Result<Self, sqlx::Error> {
        Ok(Self {
            id: row.try_get("id")?,
            username: row.try_get("username")?,
            role: row.try_get("role")?,
            is_owner: row.try_get::<i64, _>("is_owner")? != 0,
            enabled: row.try_get::<i64, _>("enabled")? != 0,
            password_change_required: row.try_get::<i64, _>("password_change_required")? != 0,
        })
    }
}

impl User {
    pub fn is_admin(&self) -> bool {
        self.role == "admin" || self.is_owner
    }

    pub fn is_owner(&self) -> bool {
        self.is_owner
    }

    pub fn public_role(&self) -> &'static str {
        if self.is_owner {
            "owner"
        } else if self.role == "admin" {
            "admin"
        } else {
            "user"
        }
    }
}

#[derive(Clone, Debug)]
pub struct SessionUser {
    pub session_id: i64,
    pub user: User,
    pub csrf_token: String,
    pub reauthenticated_at: Option<i64>,
}

#[derive(Clone, Debug)]
pub struct Invitation {
    pub id: i64,
    pub token_prefix: String,
    pub token: Option<String>,
    pub comment: Option<String>,
    pub created_at: i64,
    pub created_by_username: String,
    pub expires_at: i64,
    pub redeemed: bool,
    pub redeemed_at: Option<i64>,
    pub redeemed_by_username: Option<String>,
    pub revoked: bool,
}

impl<'r> FromRow<'r, AnyRow> for Invitation {
    fn from_row(row: &'r AnyRow) -> Result<Self, sqlx::Error> {
        Ok(Self {
            id: row.try_get("id")?,
            token_prefix: row.try_get("token_prefix")?,
            token: row.try_get("token")?,
            comment: row.try_get("comment")?,
            created_at: row.try_get("created_at")?,
            created_by_username: row.try_get("created_by_username")?,
            expires_at: row.try_get("expires_at")?,
            redeemed: row.try_get::<i64, _>("redeemed")? != 0,
            redeemed_at: row.try_get("redeemed_at")?,
            redeemed_by_username: row.try_get("redeemed_by_username")?,
            revoked: row.try_get::<i64, _>("revoked")? != 0,
        })
    }
}

impl Invitation {
    pub fn status(&self) -> &'static str {
        if self.redeemed {
            "Redeemed"
        } else if self.revoked {
            "Revoked"
        } else if self.expires_at <= unix_timestamp() {
            "Expired"
        } else {
            "Active"
        }
    }

    pub fn is_active(&self) -> bool {
        !self.redeemed && !self.revoked && self.expires_at > unix_timestamp()
    }
}

pub(crate) fn hash(value: &str) -> String {
    sha256_hex(value)
}

pub(crate) fn random_token(length: usize) -> String {
    rand::rng()
        .sample_iter(Alphanumeric)
        .take(length)
        .map(char::from)
        .collect()
}

pub fn password_hash(password: &str) -> DomainResult<String> {
    if password.chars().count() < 12 {
        return Err(DomainError::validation_code(
            "invalid_password",
            "Password must contain at least 12 characters",
        ));
    }
    let salt = SaltString::encode_b64(&rand::random::<[u8; 16]>())
        .map_err(|error| DomainError::internal(error.to_string()))?;
    Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map(|hash| hash.to_string())
        .map_err(|error| DomainError::internal(error.to_string()))
}

pub(crate) fn validate_username(username: &str) -> DomainResult<&str> {
    let username = username.trim();
    if username.len() < 3
        || username.len() > 64
        || !username
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
    {
        return Err(DomainError::validation_code(
            "invalid_username",
            "Username must be 3-64 ASCII letters, numbers, underscores, or hyphens",
        ));
    }
    Ok(username)
}

pub async fn verify_user(
    repo: &Database,
    username: &str,
    password: &str,
) -> DomainResult<Option<VerifiedUser>> {
    #[derive(FromRow)]
    struct UserPassword {
        id: i64,
        username: String,
        role: String,
        is_owner: i64,
        enabled: i64,
        password_change_required: i64,
        password_hash: String,
    }
    let row = sqlx::query_as::<_, UserPassword>(
        "SELECT id,username,role,is_owner,enabled,password_change_required,password_hash
         FROM users WHERE username=$1",
    )
    .bind(username)
    .fetch_optional(repo.pool())
    .await
    .map_err(DomainError::from)?;
    let encoded = row
        .as_ref()
        .map(|value| value.password_hash.as_str())
        .unwrap_or(DUMMY_PASSWORD_HASH.as_str());
    let valid = PasswordHash::new(encoded).ok().is_some_and(|parsed| {
        Argon2::default()
            .verify_password(password.as_bytes(), &parsed)
            .is_ok()
    });
    Ok(row.and_then(|value| {
        (valid && value.enabled != 0).then_some(VerifiedUser {
            user: User {
                id: value.id,
                username: value.username,
                role: value.role,
                is_owner: value.is_owner != 0,
                enabled: value.enabled != 0,
                password_change_required: value.password_change_required != 0,
            },
            password_hash: value.password_hash,
        })
    }))
}

pub async fn create_session(
    repo: &Database,
    verified: &VerifiedUser,
    remember: bool,
    client: Option<(&str, &str)>,
) -> DomainResult<(String, String, i64)> {
    let token = random_token(64);
    let csrf = random_token(48);
    let created_at = unix_timestamp();
    let expires_at = created_at + if remember { 30 * 86400 } else { 12 * 3600 };
    let _write_guard = repo.lock_writes().await;
    let mut tx = repo.pool().begin().await.map_err(DomainError::from)?;
    verified.check(repo, &mut tx).await?;
    let user_id = verified.id;
    sqlx::query("DELETE FROM sessions WHERE user_id=$1 AND expires_at<=$2")
        .bind(user_id)
        .bind(created_at)
        .execute(&mut *tx)
        .await
        .map_err(DomainError::from)?;
    sqlx::query(
        "INSERT INTO sessions(user_id,token_hash,csrf_token,created_at,expires_at,last_used_at,reauthenticated_at,login_ip,client_label)
         VALUES($1,$2,$3,$4,$5,$4,$4,$6,$7)",
    )
    .bind(user_id)
    .bind(hash(&token))
    .bind(&csrf)
    .bind(created_at)
    .bind(expires_at)
.bind(client.map(|(ip,_)|ip)).bind(client.map(|(_,label)|label))
    .execute(&mut *tx)
    .await
    .map_err(DomainError::from)?;
    sqlx::query("UPDATE users SET last_login_at=$2 WHERE id=$1")
        .bind(user_id)
        .bind(created_at)
        .execute(&mut *tx)
        .await
        .map_err(DomainError::from)?;
    sqlx::query(
        "DELETE FROM sessions WHERE user_id=$1 AND id NOT IN (
           SELECT id FROM sessions WHERE user_id=$1
           ORDER BY last_used_at DESC,id DESC LIMIT 20
         )",
    )
    .bind(user_id)
    .execute(&mut *tx)
    .await
    .map_err(DomainError::from)?;
    tx.commit().await.map_err(DomainError::from)?;
    Ok((token, csrf, expires_at))
}

pub async fn session_user(repo: &Database, token: &str) -> DomainResult<Option<SessionUser>> {
    #[derive(FromRow)]
    struct SessionRow {
        id: i64,
        username: String,
        role: String,
        is_owner: i64,
        enabled: i64,
        password_change_required: i64,
        csrf_token: String,
        session_id: i64,
        last_used_at: i64,
        reauthenticated_at: Option<i64>,
    }
    let row = sqlx::query_as::<_, SessionRow>(
        "SELECT u.id,u.username,u.role,u.is_owner,u.enabled,u.password_change_required,
                s.csrf_token,s.id AS session_id,s.reauthenticated_at,s.last_used_at
         FROM sessions s JOIN users u ON u.id=s.user_id
         WHERE s.token_hash=$1 AND s.expires_at>$2 AND u.enabled=1",
    )
    .bind(hash(token))
    .bind(unix_timestamp())
    .fetch_optional(repo.pool())
    .await
    .map_err(DomainError::from)?;
    let current = unix_timestamp();
    if let Some(value) = &row {
        if super::activity_refresh_due(Some(value.last_used_at), current) {
            let _ =
                sqlx::query("UPDATE sessions SET last_used_at=$2 WHERE id=$1 AND last_used_at<$3")
                    .bind(value.session_id)
                    .bind(current)
                    .bind(current.saturating_sub(super::ACTIVITY_REFRESH_SECONDS))
                    .execute(repo.pool())
                    .await;
        }
    }
    Ok(row.map(|value| SessionUser {
        session_id: value.session_id,
        user: User {
            id: value.id,
            username: value.username,
            role: value.role,
            is_owner: value.is_owner != 0,
            enabled: value.enabled != 0,
            password_change_required: value.password_change_required != 0,
        },
        csrf_token: value.csrf_token,
        reauthenticated_at: value.reauthenticated_at,
    }))
}

pub async fn delete_session(repo: &Database, token: &str) -> DomainResult<()> {
    sqlx::query("DELETE FROM sessions WHERE token_hash=$1")
        .bind(hash(token))
        .execute(repo.pool())
        .await
        .map(|_| ())
        .map_err(DomainError::from)
}

pub async fn mark_session_reauthenticated(repo: &Database, token: &str) -> DomainResult<()> {
    let result = sqlx::query(
        "UPDATE sessions SET reauthenticated_at=$2 WHERE token_hash=$1 AND expires_at>$2",
    )
    .bind(hash(token))
    .bind(unix_timestamp())
    .execute(repo.pool())
    .await
    .map_err(DomainError::from)?;
    if result.rows_affected() == 0 {
        return Err(DomainError::unauthorized(
            "invalid_session",
            "Session is no longer valid",
        ));
    }
    Ok(())
}

pub async fn list_users(repo: &Database) -> DomainResult<Vec<User>> {
    sqlx::query_as(
        "SELECT id,username,role,is_owner,enabled,password_change_required
         FROM users ORDER BY username",
    )
    .fetch_all(repo.pool())
    .await
    .map_err(DomainError::from)
}

#[cfg(test)]
mod tests {
    use super::{random_token, Invitation};

    #[test]
    fn random_tokens_have_the_requested_alphanumeric_shape() {
        for length in [0, 1, 48, 64] {
            let token = random_token(length);
            assert_eq!(token.len(), length);
            assert!(token.bytes().all(|byte| byte.is_ascii_alphanumeric()));
        }
    }

    #[test]
    fn invitation_status_respects_terminal_states_and_expiration() {
        let invitation = |expires_at, redeemed, revoked| Invitation {
            id: 1,
            token_prefix: "example".to_string(),
            token: None,
            comment: None,
            created_at: 1,
            created_by_username: "admin".to_string(),
            expires_at,
            redeemed,
            redeemed_at: None,
            redeemed_by_username: None,
            revoked,
        };
        assert_eq!(invitation(i64::MAX, false, false).status(), "Active");
        assert_eq!(invitation(0, false, false).status(), "Expired");
        assert_eq!(invitation(i64::MAX, true, false).status(), "Redeemed");
        assert_eq!(invitation(i64::MAX, false, true).status(), "Revoked");
    }
}
