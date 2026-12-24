pub(super) fn add_scope_extensions(openapi: &mut utoipa::openapi::OpenApi) {
    use utoipa::openapi::extensions::Extensions;
    for item in openapi.paths.paths.values_mut() {
        for operation in [
            &mut item.get,
            &mut item.post,
            &mut item.patch,
            &mut item.delete,
            &mut item.put,
        ]
        .into_iter()
        .flatten()
        {
            let scopes = operation_scopes(operation.operation_id.as_deref().unwrap_or(""));
            if !scopes.is_empty() {
                let mut extensions =
                    Extensions::from_iter([("x-racebin-scopes", serde_json::json!(scopes))]);
                if operation.operation_id.as_deref() == Some("get_paste_source") {
                    extensions.insert(
                        "x-racebin-authorization".into(),
                        serde_json::json!({
                            "anyOf": [
                                {"scope": "paste:read", "relationship": "owner"},
                                {"scope": "paste:manage"}
                            ]
                        }),
                    );
                }
                operation.extensions = Some(extensions);
            }
        }
    }
}

pub(super) fn operation_scopes(operation_id: &str) -> &'static [&'static str] {
    match operation_id {
        "list_uploads" | "list_upload_folders" => &["upload:list"],
        "get_upload" => &["upload:read"],
        "create_upload"
        | "update_upload"
        | "create_upload_folder"
        | "rename_upload_folder"
        | "delete_upload_folder"
        | "move_uploads" => &["upload:write"],
        "delete_upload" => &["upload:delete"],
        "admin_uploads" => &["upload:manage"],
        "list_pastes" | "list_folders" => &["paste:list"],
        "get_paste" | "get_paste_raw" | "get_paste_source" | "read_paste" | "get_attachment"
        | "get_archive" | "get_qr" => &["paste:read"],
        "create_paste"
        | "update_paste"
        | "convert_paste_content"
        | "upload_attachments"
        | "create_folder"
        | "rename_folder"
        | "delete_folder"
        | "move_pastes"
        | "delete_attachment" => &["paste:write"],
        "delete_paste" => &["paste:delete"],
        "list_keys" | "create_key" | "update_key" | "delete_key" => &["api_key:manage"],
        "admin_pastes" => &["paste:manage"],
        "admin_set_hosting"
        | "admin_bulk_users"
        | "admin_users"
        | "admin_summary"
        | "admin_user"
        | "admin_update_user"
        | "admin_create_password_reset"
        | "admin_revoke_user_sessions" => &["user:manage"],
        "admin_invitations"
        | "admin_create_invitation"
        | "admin_update_invitation"
        | "admin_revoke_invitation" => &["invitation:manage"],
        "admin_keys" | "admin_update_key" | "admin_delete_key" | "admin_revoke_user_keys" => {
            &["api_key:manage"]
        }
        _ => &[],
    }
}
