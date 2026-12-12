use crate::accounts::{self as accounts, api_keys};
use crate::time::unix_timestamp;

#[derive(Clone, Debug)]
pub enum Principal {
    Anonymous,
    Session(accounts::SessionUser),
    ApiKey(api_keys::ApiKey),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Permission {
    ManageUploads,
    ManagePastes,
    ManageUsers,
    ManageInvitations,
    ManageApiKeys,
    ManageAdministrators,
    ConfigureInstance,
    TransferOwnership,
    ReadAuditLog,
}

impl Permission {
    pub fn id(self) -> &'static str {
        match self {
            Self::ManageUploads => "upload:manage",
            Self::ManagePastes => "paste:manage",
            Self::ManageUsers => "user:manage",
            Self::ManageInvitations => "invitation:manage",
            Self::ManageApiKeys => "api_key:manage",
            Self::ManageAdministrators => "administrator:manage",
            Self::ConfigureInstance => "instance:configure",
            Self::TransferOwnership => "ownership:transfer",
            Self::ReadAuditLog => "audit:read",
        }
    }

    fn owner_only(self) -> bool {
        matches!(
            self,
            Self::ManageAdministrators
                | Self::ConfigureInstance
                | Self::TransferOwnership
                | Self::ReadAuditLog
        )
    }
}

pub const ADMIN_PERMISSIONS: &[Permission] = &[
    Permission::ManageUploads,
    Permission::ManagePastes,
    Permission::ManageUsers,
    Permission::ManageInvitations,
    Permission::ManageApiKeys,
];

pub const OWNER_PERMISSIONS: &[Permission] = &[
    Permission::ManageAdministrators,
    Permission::ConfigureInstance,
    Permission::TransferOwnership,
    Permission::ReadAuditLog,
];

impl Principal {
    pub fn user_id(&self) -> Option<i64> {
        match self {
            Self::Session(session) => Some(session.user.id),
            Self::ApiKey(key) => key.user_id,
            Self::Anonymous => None,
        }
    }

    /// A consuming-read retry belongs to one authenticated credential, not
    /// merely to a user (or to anyone who knows an anonymous retry key).
    pub(super) fn read_receipt_subject(&self) -> Option<String> {
        match self {
            Self::Session(session) => Some(format!("session:{}", session.csrf_token)),
            Self::ApiKey(key) => Some(format!("api-key:{}", key.id)),
            Self::Anonymous => None,
        }
    }

    pub fn is_admin(&self) -> bool {
        matches!(self, Self::Session(session) if session.user.is_admin())
    }

    pub(crate) fn owns_paste(&self, owner_id: Option<i64>) -> bool {
        owner_id.is_some_and(|owner| self.user_id() == Some(owner))
    }

    pub fn is_owner(&self) -> bool {
        matches!(self, Self::Session(session) if session.user.is_owner())
    }

    pub fn allows(&self, permission: Permission) -> bool {
        match self {
            Self::Session(session) => {
                if permission.owner_only() {
                    session.user.is_owner()
                } else {
                    session.user.is_admin()
                }
            }
            Self::ApiKey(key) => !permission.owner_only() && key.has_scope(permission.id()),
            Self::Anonymous => false,
        }
    }

    pub fn permissions(&self) -> Vec<&'static str> {
        ADMIN_PERMISSIONS
            .iter()
            .chain(OWNER_PERMISSIONS)
            .copied()
            .filter(|permission| self.allows(*permission))
            .map(Permission::id)
            .collect()
    }

    pub fn has_recent_authentication(&self) -> bool {
        matches!(self, Self::Session(session) if session.reauthenticated_at
            .is_some_and(|timestamp| timestamp >= unix_timestamp() - accounts::RECENT_AUTHENTICATION_SECONDS))
    }

    pub(super) fn is_session_owner(&self, owner_id: Option<i64>) -> bool {
        matches!(self, Self::Session(session) if Some(session.user.id) == owner_id)
    }

    pub fn can_bypass_read_limit(&self, owner_id: Option<i64>) -> bool {
        self.can("paste:manage")
            || self.is_session_owner(owner_id)
            || matches!(self, Self::ApiKey(key) if self.owns_paste(owner_id) && key.has_scope("paste:read"))
    }

    pub fn can(&self, scope: &str) -> bool {
        let permission = match scope {
            "upload:manage" => Some(Permission::ManageUploads),
            "paste:manage" => Some(Permission::ManagePastes),
            "user:manage" => Some(Permission::ManageUsers),
            "invitation:manage" => Some(Permission::ManageInvitations),
            "api_key:manage" => Some(Permission::ManageApiKeys),
            _ => None,
        };
        permission.map_or_else(
            || self.is_admin() || matches!(self, Self::ApiKey(key) if key.has_scope(scope)),
            |permission| self.allows(permission),
        )
    }
}

#[cfg(test)]
mod tests {
    use crate::accounts::api_keys::ApiKey;
    use crate::accounts::{SessionUser, User};
    use crate::pastes::validation::can_read;
    use crate::pastes::Permission;
    use crate::pastes::{Attachment, Paste, Principal};

    #[test]
    fn owner_permissions_are_a_strict_session_only_superset() {
        let session = |is_owner| {
            Principal::Session(SessionUser {
                session_id: 0,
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
            assert!(crate::pastes::validation::authorize_owner(&principal, &paste, scope).is_err());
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
