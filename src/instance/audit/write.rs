use super::*;
use serde_json::{json, Value};
use sqlx::AnyConnection;

// Keep persisted identifiers, target kinds and searchable UI verbs in one catalog.
macro_rules! actions {
    ($($variant:ident => ($code:literal,$target:literal,$label:literal)),+ $(,)?) => {
        #[derive(Debug,Clone,Copy)]
        pub enum Action { $($variant),+ }
        impl Action {
            fn identifiers(self)->(&'static str,&'static str){
                match self { $(Self::$variant=>($code,$target)),+ }
            }
            pub const LABELS:&'static [(&'static str,&'static str)]=&[$(($code,$label)),+];
        }
    }
}

actions! {
    Settings => ("instance.settings_changed", "instance", "Changed site settings"),
    DeletePaste => ("paste.deleted", "paste", "Deleted paste"),
    DeleteUpload => ("upload.deleted", "upload", "Deleted upload"),
    Bulk => ("user.bulk_action", "user", "Applied bulk action to"),
    Hosting => ("user.hosting_changed", "user", "Changed hosting permissions for"),
    Role => ("user.role_changed", "user", "Changed role for"),
    Access => ("user.access_changed", "user", "Changed account access for"),
    EndSession => ("user.session_revoked", "user", "Ended a session for"),
    EndSessions => ("user.sessions_revoked", "user", "Signed out all sessions for"),
    RevokeKeys => ("user.api_keys_revoked", "user", "Revoked all API keys for"),
    ResetLink => ("user.password_reset_created", "user", "Created a password reset link for"),
    Invite => ("invitation.created", "invitation", "Created invitation"),
    RevokeInvite => ("invitation.revoked", "invitation", "Revoked invitation"),
    EditInvite => ("invitation.comment_updated", "invitation", "Edited invitation note"),
    Transfer => ("ownership.transferred", "user", "Transferred ownership to"),
    KeyAccess => ("api_key.access_changed", "api_key", "Changed access for API key"),
    DeleteKey => ("api_key.deleted", "api_key", "Deleted API key"),
    CreateKey => ("api_key.created", "api_key", "Created API key"),
    Redeem => ("invitation.redeemed", "invitation", "Redeemed invitation"),
    Password => ("user.password_changed", "user", "Changed password"),
    Reset => ("user.password_reset_completed", "user", "Completed password reset"),
    Login => ("auth.login", "user", "Signed in"),
    Logout => ("auth.logout", "user", "Signed out"),
    FailedLogin => ("auth.login_failed", "user", "Failed sign-in"),
}

#[derive(Debug, Clone)]
pub struct Actor {
    pub id: Option<i64>,
    username: Option<String>,
    key: Option<(i64, String)>,
    ip: Option<String>,
    method: &'static str,
}

impl Actor {
    pub fn browser(id: Option<i64>, ip: String) -> Self {
        Self {
            id,
            username: None,
            key: None,
            ip: (ip != "unknown").then_some(ip),
            method: "session",
        }
    }
    pub fn authenticated(p: &Principal, ip: String) -> Self {
        let mut actor = Self::browser(p.user_id(), ip);
        match p {
            Principal::Session(s) => actor.username = Some(s.user.username.clone()),
            Principal::ApiKey(k) => {
                actor.username = k.owner_username.clone();
                actor.key = Some((k.id, k.name.clone()));
                actor.method = "api_key";
            }
            Principal::Anonymous => {}
        }
        actor
    }
}

pub struct Event {
    action: Action,
    id: Option<String>,
    label: Option<String>,
    affected: Option<i64>,
    details: Value,
    group: Option<String>,
}

impl Event {
    pub fn new(action: Action) -> Self {
        Self {
            action,
            id: None,
            label: None,
            affected: None,
            details: json!({}),
            group: None,
        }
    }
    pub fn user(action: Action, id: i64) -> Self {
        Self::new(action).target(id, None).affected(Some(id))
    }
    pub fn target(mut self, id: impl ToString, label: Option<String>) -> Self {
        self.id = Some(id.to_string());
        self.label = label.filter(|l| !l.trim().is_empty());
        self
    }
    pub fn affected(mut self, id: Option<i64>) -> Self {
        self.affected = id;
        self
    }
    pub fn details(mut self, details: Value) -> Self {
        self.details = details;
        self
    }
    pub fn group(mut self, id: &str) -> Self {
        self.group = Some(id.to_owned());
        self
    }
    pub fn key(action: Action, key: &ApiKey) -> Self {
        Self::new(action)
            .target(key.id, Some(key.name.clone()))
            .affected(key.user_id)
    }

    // For operations already committed, report failures without retrying the mutation.
    pub async fn record(self, repo: &Database, actor: &Actor) {
        let action = self.action;
        let result = async {
            let mut conn = repo.pool().acquire().await?;
            self.insert(&mut conn, actor).await
        }
        .await;
        if let Err(e) = result {
            log::error!("Failed to record audit event {action:?}: {e:?}");
        }
    }

    pub async fn insert(mut self, conn: &mut AnyConnection, actor: &Actor) -> DomainResult<()> {
        let (action, kind) = self.action.identifiers();
        let username = match (&actor.username, actor.id) {
            (Some(name), _) => name.clone(),
            (_, Some(id)) => username_for_target(conn, id)
                .await?
                .unwrap_or_else(|| format!("User #{id}")),
            _ if actor.key.is_some() => "API key".into(),
            _ => "Anonymous".into(),
        };
        if let Some(id) = self.affected {
            let name = if Some(id) == actor.id {
                Some(username.clone())
            } else {
                username_for_target(conn, id).await?
            };
            if kind == "user" {
                self.label = name;
            } else if let Some(name) = name {
                self.details["owner_username"] = json!(name);
            }
        }
        if let Some((id, _)) = &actor.key {
            self.details["actor_key_id"] = json!(id);
        }
        sqlx::query("INSERT INTO audit_events(actor_user_id,actor_username,actor_api_key_id,action,target_type,target_id,target_label,details,created_at,client_ip,actor_key_name,method,affected_user_id,group_id)
        VALUES($1,$2,(SELECT id FROM api_keys WHERE id=$3),$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14)")
        .bind(actor.id).bind(username).bind(actor.key.as_ref().map(|k|k.0))
        .bind(action).bind(kind).bind(self.id).bind(self.label).bind(self.details.to_string())
        .bind(unix_timestamp()).bind(&actor.ip).bind(actor.key.as_ref().map(|k|k.1.as_str()))
        .bind(actor.method).bind(self.affected).bind(self.group).execute(conn).await?;
        Ok(())
    }
}

async fn username_for_target(conn: &mut AnyConnection, id: i64) -> DomainResult<Option<String>> {
    Ok(sqlx::query_scalar("SELECT username FROM users WHERE id=$1")
        .bind(id)
        .fetch_optional(conn)
        .await?)
}

pub fn changes(before: Value, after: Value) -> Value {
    let mut result = json!({});
    if let Some(fields) = after.as_object() {
        for (key, value) in fields {
            if before[key] != *value {
                result[key] = json!({"before":before[key],"after":value});
            }
        }
    }
    result
}
