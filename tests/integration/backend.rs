use super::*;
use racebin::pastes::ErrorKind;

pub(super) async fn backend_contract(repo: Database) {
    let actor = |id| racebin::instance::audit::Actor::browser(Some(id), "127.0.0.1".into());
    let initial_settings = racebin::instance::settings::initialize(&repo, &racebin::args::ARGS)
        .await
        .unwrap();
    assert_eq!(
        initial_settings.site_name,
        racebin::args::ARGS
            .site_name
            .as_deref()
            .unwrap_or("Racebin")
    );
    insert_user(&repo, 1, "administrator", "admin").await;
    insert_user(&repo, 2, "paste-owner", "user").await;
    sqlx::query("UPDATE users SET is_owner=1 WHERE id=1")
        .execute(repo.pool())
        .await
        .unwrap();
    let owner_protected = accounts::update_user(&repo, 1, Some(false), None)
        .await
        .unwrap_err();
    assert_eq!(owner_protected.code, "owner_protected");
    accounts::set_role(&repo, 2, true).await.unwrap();
    accounts::transfer_ownership(&repo, &actor(1), 2)
        .await
        .unwrap();
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT is_owner FROM users WHERE id=2")
            .fetch_one(repo.pool())
            .await
            .unwrap(),
        1
    );
    accounts::transfer_ownership(&repo, &actor(2), 1)
        .await
        .unwrap();
    accounts::set_role(&repo, 2, false).await.unwrap();
    let mut changed_settings = initial_settings.clone();
    changed_settings.site_name = "Contract site".into();
    changed_settings.public_explore_enabled = false;
    let changed_settings =
        racebin::instance::settings::replace(&repo, &actor(1), &changed_settings)
            .await
            .unwrap();
    assert_eq!(changed_settings.site_name, "Contract site");
    assert!(!changed_settings.public_explore_enabled);
    audit_contract(&repo).await;
    sqlx::query("UPDATE users SET is_owner=0 WHERE id=1")
        .execute(repo.pool())
        .await
        .unwrap();
    let last_admin = accounts::update_user(&repo, 1, Some(false), Some(false))
        .await
        .unwrap_err();
    assert_eq!(last_admin.code, "last_administrator");
    assert_eq!(
        last_admin.message,
        "The last enabled administrator cannot be disabled"
    );
    let administrator: (String, i64) = sqlx::query_as("SELECT role,enabled FROM users WHERE id=1")
        .fetch_one(repo.pool())
        .await
        .unwrap();
    assert_eq!(administrator, ("admin".to_string(), 1));
    accounts::update_user(&repo, 2, Some(false), Some(true))
        .await
        .unwrap();
    let updated_user: (String, i64) = sqlx::query_as("SELECT role,enabled FROM users WHERE id=2")
        .fetch_one(repo.pool())
        .await
        .unwrap();
    assert_eq!(updated_user, ("admin".to_string(), 0));
    accounts::update_user(&repo, 2, Some(true), Some(false))
        .await
        .unwrap();
    let services = PasteService::new(repo.clone());
    let owner = principal(2, "paste-owner", "user");
    let administrator = principal(1, "administrator", "admin");
    let anonymous = Principal::Anonymous;

    for key in [None, Some("creation-attachment-timestamps")] {
        let creation = services
            .create_paste_idempotent(
                &owner,
                &paste_input("initial attachment timestamps", "private"),
                key,
                "initial-attachment",
                1,
            )
            .await
            .unwrap();
        let racebin::pastes::PasteCreation::Pending {
            paste: pending,
            ownership,
        } = creation
        else {
            panic!("attachment creation must be pending");
        };
        services
            .add_creation_attachments(
                &owner,
                &pending.id,
                &[attachment("initial.txt", "initial-file", 1)],
            )
            .await
            .unwrap();
        if let racebin::pastes::CreationOwnership::Idempotent { key, token } = ownership {
            assert!(services
                .complete_create_idempotency(&owner, &key, &token)
                .await
                .unwrap());
        } else {
            services
                .complete_pending_creation(&owner, &pending.id)
                .await
                .unwrap();
        }
        let created = services
            .get_paste(&owner, &pending.id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(created.modified_at, None);
        assert_eq!(created.attachments.len(), 1);
        services
            .add_attachments(
                &owner,
                &pending.id,
                &[attachment("later.txt", "later-file", 1)],
                Some(created.revision),
            )
            .await
            .unwrap();
        let edited = services
            .get_paste(&owner, &pending.id)
            .await
            .unwrap()
            .unwrap();
        assert!(edited.modified_at.is_some());
        services
            .delete_paste(&owner, &pending.id, None)
            .await
            .unwrap();
    }

    let mut managed_limited_input = paste_input("managed limited read", "unlisted");
    managed_limited_input.read_limit = Some(Some(1));
    let managed_limited = services
        .create_paste(&owner, &managed_limited_input)
        .await
        .unwrap();
    let managed_read = services
        .read_paste(&administrator, &managed_limited.id, None)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(managed_read.paste.read_count, 0);
    assert_eq!(managed_read.grant_token, None);
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT read_count FROM pastes WHERE id=$1")
            .bind(&managed_limited.id)
            .fetch_one(repo.pool())
            .await
            .unwrap(),
        0
    );

    let attachment_limit_paste = services
        .create_paste(&owner, &paste_input("attachment limit", "private"))
        .await
        .unwrap();
    let maximum_attachments = (0..racebin::limits::MAX_ATTACHMENTS_PER_PASTE)
        .map(|index| NewAttachment {
            filename: format!("attachment-{index}.txt"),
            storage_key: format!("attachment-store-{index}"),
            size_bytes: 1,
        })
        .collect::<Vec<_>>();
    services
        .add_attachments(
            &owner,
            &attachment_limit_paste.id,
            &maximum_attachments,
            None,
        )
        .await
        .unwrap();
    let excess = [attachment("excess.txt", "excess-store", 1)];
    let error = services
        .add_attachments(&owner, &attachment_limit_paste.id, &excess, None)
        .await
        .unwrap_err();
    assert_eq!(error.code, "too_many_attachments");
    let stored_count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM attachments WHERE paste_id=$1")
            .bind(&attachment_limit_paste.id)
            .fetch_one(repo.pool())
            .await
            .unwrap();
    assert_eq!(
        stored_count,
        racebin::limits::MAX_ATTACHMENTS_PER_PASTE as i64
    );
    let revision = services
        .get_source(&owner, &attachment_limit_paste.id)
        .await
        .unwrap()
        .unwrap()
        .revision;
    let empty_error = services
        .add_attachments(&owner, &attachment_limit_paste.id, &[], Some(revision))
        .await
        .unwrap_err();
    assert_eq!(empty_error.code, "invalid_attachment");
    assert_eq!(
        services
            .get_source(&owner, &attachment_limit_paste.id)
            .await
            .unwrap()
            .unwrap()
            .revision,
        revision
    );
    let unsupported_kind = PasteInput {
        content_kind: Some("redirect".into()),
        ..paste_input("unsupported", "public")
    };
    assert!(services
        .create_paste(&owner, &unsupported_kind)
        .await
        .unwrap_err()
        .message
        .contains("Format"));

    let verified = accounts::verify_user(&repo, "paste-owner", "correct horse battery staple")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(verified.id, 2);
    assert!(
        accounts::verify_user(&repo, "paste-owner", "wrong password")
            .await
            .unwrap()
            .is_none()
    );
    let (session_token, _, _) = accounts::create_session(&repo, &verified, false, None)
        .await
        .unwrap();
    let authority = accounts::AdminTargetAuthority::new(None);
    use accounts::AccountAction;
    for ids in [&[2, 9999], &[1, 2], &[2, 2]] {
        assert!(
            accounts::bulk_accounts(&repo, &actor(1), ids, AccountAction::EnableFiles)
                .await
                .is_err()
        );
    }
    let before = accounts::admin_user(&repo, 2).await.unwrap().unwrap();
    assert!(!before.file_hosting);
    accounts::bulk_accounts(&repo, &actor(1), &[2], AccountAction::EnableImages)
        .await
        .unwrap();
    let after = accounts::admin_user(&repo, 2).await.unwrap().unwrap();
    assert!(after.image_hosting);
    let filtered = accounts::list_admin_users(
        &repo,
        &accounts::AdminUserListQuery {
            password_change_required: Some(false),
            image_hosting: Some(true),
            file_hosting: Some(false),
            search: None,
            role: Some("user"),
            enabled: Some(true),
            sort: "upload_storage",
            descending: true,
            page: 1,
            page_size: 25,
        },
    )
    .await
    .unwrap();
    assert_eq!(filtered.total_items, 1);
    assert_eq!(filtered.items[0].id, 2);
    assert!(!after.file_hosting);
    assert_eq!(after.upload_quota_bytes, before.upload_quota_bytes);
    accounts::bulk_accounts(&repo, &actor(1), &[2], AccountAction::DisableImages)
        .await
        .unwrap();
    let (second, _, _) =
        accounts::create_session(&repo, &verified, false, Some(("192.0.2.1", "Browser")))
            .await
            .unwrap();
    let sessions = accounts::active_sessions(&repo, 2, authority)
        .await
        .unwrap();
    let row = sessions.iter().find(|s| s.login_ip.is_some()).unwrap();
    assert_eq!(row.client_label.as_deref(), Some("Browser"));
    assert!(accounts::revoke_session(&repo, 1, row.id, authority)
        .await
        .is_err());
    accounts::revoke_session(&repo, 2, row.id, authority)
        .await
        .unwrap();
    assert!(accounts::session_user(&repo, &second)
        .await
        .unwrap()
        .is_none());
    let last_login: Option<i64> = sqlx::query_scalar("SELECT last_login_at FROM users WHERE id=2")
        .fetch_one(repo.pool())
        .await
        .unwrap();
    assert!(last_login.is_some());
    assert_eq!(
        accounts::session_user(&repo, &session_token)
            .await
            .unwrap()
            .unwrap()
            .user
            .id,
        2
    );

    let invitation = accounts::create_invitation(&repo, 1, Some("For a reader"))
        .await
        .unwrap();
    let invalid_invitation =
        accounts::redeem_invitation(&repo, "invalid-token", "valid-name", "short", "127.0.0.1")
            .await
            .unwrap_err();
    assert_eq!(invalid_invitation.code, "invalid_invitation");
    assert_eq!(
        accounts::list_invitations(&repo, false, None, None, 1, 25)
            .await
            .unwrap()
            .items[0]
            .token
            .as_deref(),
        Some(invitation.as_str())
    );
    let matching = accounts::list_invitations(&repo, false, Some("reader"), None, 1, 25)
        .await
        .unwrap();
    assert_eq!(matching.total_items, 1);
    assert_eq!(matching.items[0].comment.as_deref(), Some("For a reader"));
    assert!(!matching.items[0].created_by_username.is_empty());
    let invited = accounts::redeem_invitation(
        &repo,
        &invitation,
        "invited-user",
        "another correct horse battery staple",
        "127.0.0.1",
    )
    .await
    .unwrap();
    let invitations = accounts::list_invitations(&repo, true, None, None, 1, 25)
        .await
        .unwrap()
        .items;
    assert_eq!(
        invitations[0].redeemed_by_username.as_deref(),
        Some("invited-user")
    );
    assert!(invitations[0].token.is_none());
    assert!(invitations[0].redeemed_at.is_some());
    assert_eq!(invited.username, "invited-user");
    assert!(accounts::update_invitation_comment(
        &repo,
        invitations[0].id,
        Some("Redeemed invitation")
    )
    .await
    .unwrap());
    assert_eq!(
        accounts::list_invitations(
            &repo,
            true,
            Some("redeemed invitation"),
            Some("redeemed"),
            1,
            25
        )
        .await
        .unwrap()
        .total_items,
        1
    );

    accounts::create_invitation(&repo, 1, Some("Revoked invitation"))
        .await
        .unwrap();
    let revoked = accounts::list_invitations(&repo, false, None, None, 1, 25)
        .await
        .unwrap()
        .items
        .remove(0);
    assert!(accounts::revoke_invitation(&repo, revoked.id)
        .await
        .unwrap());
    accounts::create_invitation(&repo, 1, Some("Expired invitation"))
        .await
        .unwrap();
    // Age all three records past the former 30-day retention cutoff.
    sqlx::query("UPDATE invitations SET expires_at=$1")
        .bind(racebin::time::unix_timestamp() - 3_000_000)
        .execute(repo.pool())
        .await
        .unwrap();
    let active = accounts::create_invitation(&repo, 1, Some("Active invitation"))
        .await
        .unwrap();
    repo.purge_expired(racebin::time::unix_timestamp())
        .await
        .unwrap();
    for status in ["redeemed", "revoked", "expired"] {
        let history = accounts::list_invitations(&repo, true, None, Some(status), 1, 25)
            .await
            .unwrap();
        assert_eq!(history.total_items, 1, "{status}");
        assert!(history.items[0].token.is_none());
        if status == "redeemed" {
            assert_eq!(
                history.items[0].redeemed_by_username.as_deref(),
                Some("invited-user")
            );
        }
    }
    let usable = accounts::list_invitations(&repo, false, None, None, 1, 25)
        .await
        .unwrap();
    assert_eq!(usable.total_items, 1);
    assert_eq!(usable.items[0].token.as_deref(), Some(active.as_str()));

    let scopes = vec!["paste:read".to_string(), "paste:list".to_string()];
    let invalid_key = api_keys::create(&repo, Some(2), "", &scopes)
        .await
        .unwrap_err();
    assert_eq!(invalid_key.kind, ErrorKind::Validation);
    assert_eq!(invalid_key.code, "invalid_api_key_name");
    let (key, token) = api_keys::create(&repo, Some(2), "contract key", &scopes)
        .await
        .unwrap();
    assert_eq!(
        api_keys::authenticate(&repo, &token)
            .await
            .unwrap()
            .unwrap()
            .id,
        key.id
    );
    assert_eq!(
        api_keys::list_page(
            &repo,
            &api_keys::ApiKeyListQuery {
                scope: None,
                user_id: Some(2),
                include_privileged: true,
                search: None,
                enabled: None,
                sort: "created",
                descending: true,
                page: 1,
                page_size: 25,
            },
        )
        .await
        .unwrap()
        .total_items,
        1
    );
    assert!(api_keys::set_enabled_for_user(&repo, key.id, 2, false)
        .await
        .unwrap());
    assert!(api_keys::authenticate(&repo, &token)
        .await
        .unwrap()
        .is_none());
    assert!(api_keys::set_enabled_for_user(&repo, key.id, 2, true)
        .await
        .unwrap());
    sqlx::query("UPDATE users SET enabled=0 WHERE id=2")
        .execute(repo.pool())
        .await
        .unwrap();
    assert!(api_keys::authenticate(&repo, &token)
        .await
        .unwrap()
        .is_none());
    sqlx::query("UPDATE users SET enabled=1 WHERE id=2")
        .execute(repo.pool())
        .await
        .unwrap();
    assert!(api_keys::authenticate(&repo, &token)
        .await
        .unwrap()
        .is_some());
    assert!(api_keys::delete_for_user(&repo, key.id, 2).await.unwrap());

    let public = services
        .create_paste(&owner, &paste_input("searchable public", "public"))
        .await
        .unwrap();
    assert_eq!(public.modified_at, None);
    assert_eq!(
        services
            .read_paste(&anonymous, &public.id, None)
            .await
            .unwrap()
            .unwrap()
            .paste
            .modified_at,
        None,
        "recording a view must not mark a paste as modified"
    );
    let unlisted = services
        .create_paste(&owner, &paste_input("private link", "unlisted"))
        .await
        .unwrap();
    let private_paste = services
        .create_paste(&owner, &paste_input("owner secret", "private"))
        .await
        .unwrap();
    let folder = services
        .storage
        .paste_folders()
        .create(&owner, "Scripts")
        .await
        .unwrap();
    assert!(services
        .storage
        .paste_folders()
        .create(&owner, "scripts")
        .await
        .is_err());
    let moved = services
        .storage
        .paste_folders()
        .move_items(
            &owner,
            std::slice::from_ref(&private_paste.id),
            Some(folder.id),
        )
        .await
        .unwrap();
    assert_eq!(moved.len(), 1);
    assert_eq!(moved[0].0, private_paste.id);
    assert_eq!(
        services
            .get_paste(&owner, &private_paste.id)
            .await
            .unwrap()
            .unwrap()
            .folder_id,
        Some(folder.id)
    );
    assert_eq!(
        services
            .storage
            .paste_folders()
            .list(&owner)
            .await
            .unwrap()
            .items[0]
            .item_count,
        1
    );
    let folder_page = services
        .list_pastes(
            &owner,
            &PasteQuery {
                mine: Some(true),
                folder_id: Some(folder.id),
                ..PasteQuery::default()
            },
            false,
        )
        .await
        .unwrap();
    assert_eq!(folder_page.items.len(), 1);
    let deleted = services
        .storage
        .paste_folders()
        .delete(&owner, folder.id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(deleted.len(), 1);
    assert_eq!(deleted[0].0, private_paste.id);
    let unfiled_paste = services
        .get_paste(&owner, &private_paste.id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(unfiled_paste.folder_id, None);
    assert_eq!(deleted[0].1, unfiled_paste.revision);
    assert!(services
        .get_paste(&anonymous, &public.id)
        .await
        .unwrap()
        .is_some());
    assert!(services
        .get_paste(&anonymous, &unlisted.id)
        .await
        .unwrap()
        .is_some());
    assert!(services
        .get_paste(&anonymous, &private_paste.id)
        .await
        .unwrap()
        .is_none());

    let update = PasteInput {
        title: Some("updated title".to_string()),
        content: None,
        content_kind: None,
        language: None,
        visibility: None,
        expires_at: None,
        read_limit: None,
        folder_id: None,
    };
    let updated = services
        .update_paste(&owner, &public.id, &update, None)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(updated.title, "updated title");
    assert!(updated.modified_at.is_some());
    let paste_count_before: i64 = sqlx::query_scalar("SELECT count(*) FROM pastes")
        .fetch_one(repo.pool())
        .await
        .unwrap();
    let expired_input = PasteInput {
        expires_at: Some(Some(racebin::time::unix_timestamp())),
        ..paste_input("already expired", "private")
    };
    assert_eq!(
        services
            .create_paste(&owner, &expired_input)
            .await
            .unwrap_err()
            .message,
        "Expiration must be in the future"
    );
    let paste_count_after: i64 = sqlx::query_scalar("SELECT count(*) FROM pastes")
        .fetch_one(repo.pool())
        .await
        .unwrap();
    assert_eq!(paste_count_after, paste_count_before);
    let invalid_update = PasteInput {
        title: Some("must not persist".to_string()),
        expires_at: Some(Some(racebin::time::unix_timestamp())),
        ..PasteInput::default()
    };
    assert_eq!(
        services
            .update_paste(&owner, &public.id, &invalid_update, None)
            .await
            .unwrap_err()
            .message,
        "Expiration must be in the future"
    );
    assert_eq!(
        services
            .get_source(&owner, &public.id)
            .await
            .unwrap()
            .unwrap()
            .title,
        "updated title"
    );
    let search = services
        .list_pastes(
            &anonymous,
            &PasteQuery {
                search: Some("updated".to_string()),
                ..PasteQuery::default()
            },
            false,
        )
        .await
        .unwrap();
    assert_eq!(search.items.len(), 1);

    let rich_input = PasteInput {
        title: Some("Rich 100% script".into()),
        content: Some(
            "# **The Test Episode**\n\nINT. LAB - NIGHT  \n*ADA: The conversion works.*".into(),
        ),
        content_kind: Some("markdown".into()),
        language: Some("plaintext".into()),
        visibility: Some("public".into()),
        expires_at: None,
        read_limit: None,
        folder_id: None,
    };
    let rich = services.create_paste(&owner, &rich_input).await.unwrap();
    assert_eq!(rich.content_kind, "markdown");
    assert!(rich.content.contains("ADA: The conversion works."));
    let rich_search = services
        .list_pastes(
            &anonymous,
            &PasteQuery {
                search: Some("conversion works".into()),
                ..PasteQuery::default()
            },
            false,
        )
        .await
        .unwrap();
    assert_eq!(rich_search.items.len(), 1);
    let literal_wildcard_search = services
        .list_pastes(
            &anonymous,
            &PasteQuery {
                search: Some("%".into()),
                ..PasteQuery::default()
            },
            false,
        )
        .await
        .unwrap();
    assert_eq!(literal_wildcard_search.items.len(), 1);
    assert_eq!(literal_wildcard_search.items[0].id, rich.id);

    let long_excerpt = services
        .create_paste(
            &owner,
            &PasteInput {
                title: Some("bounded excerpt".into()),
                content: Some("x".repeat(700)),
                ..paste_input("", "public")
            },
        )
        .await
        .unwrap();
    let excerpt_page = services
        .list_pastes(
            &anonymous,
            &PasteQuery {
                search: Some("bounded excerpt".into()),
                ..PasteQuery::default()
            },
            false,
        )
        .await
        .unwrap();
    assert_eq!(excerpt_page.items[0].id, long_excerpt.id);
    assert_eq!(excerpt_page.items[0].content.chars().count(), 500);

    // Previously clients could save raw aliases. Listing by any spelling
    // must include both those rows and newly canonicalized ones.
    for identifier in ["bat", "batch"] {
        services
            .create_paste(
                &owner,
                &PasteInput {
                    language: Some(identifier.to_owned()),
                    ..paste_input("batch language fixture", "public")
                },
            )
            .await
            .unwrap();
    }
    for identifier in ["batch", "CMD", "dos"] {
        let matches = services
            .list_pastes(
                &anonymous,
                &PasteQuery {
                    language: Some(identifier.to_owned()),
                    ..PasteQuery::default()
                },
                false,
            )
            .await
            .unwrap();
        assert_eq!(matches.total_items, 2);
        assert_eq!(matches.items.len(), 2);
    }

    let oldest_created = services
        .create_paste(&owner, &paste_input("sorting fixture oldest", "public"))
        .await
        .unwrap();
    let middle_created = services
        .create_paste(&owner, &paste_input("sorting fixture middle", "public"))
        .await
        .unwrap();
    let newest_created = services
        .create_paste(&owner, &paste_input("sorting fixture newest", "public"))
        .await
        .unwrap();
    for (id, created_at, modified_at) in [
        (&oldest_created.id, 100_i64, Some(500_i64)),
        (&middle_created.id, 200_i64, None),
        (&newest_created.id, 300_i64, Some(350_i64)),
    ] {
        sqlx::query(
            "UPDATE pastes SET created_at=$2,updated_at=COALESCE($3,$2),modified_at=$3 WHERE id=$1",
        )
        .bind(id)
        .bind(created_at)
        .bind(modified_at)
        .execute(repo.pool())
        .await
        .unwrap();
    }
    sqlx::query("UPDATE pastes SET expires_at=$2 WHERE id=$1")
        .bind(&middle_created.id)
        .bind(racebin::time::unix_timestamp() + 3600)
        .execute(repo.pool())
        .await
        .unwrap();
    for direction in ["asc", "desc"] {
        let by_expiry = services
            .list_pastes(
                &anonymous,
                &PasteQuery {
                    search: Some("sorting fixture".into()),
                    sort: Some("expires".into()),
                    direction: Some(direction.into()),
                    ..PasteQuery::default()
                },
                false,
            )
            .await
            .unwrap();
        assert_eq!(by_expiry.items.len(), 3);
        assert_eq!(by_expiry.items[0].id, middle_created.id);
    }
    let sorted_by_creation = services
        .list_pastes(
            &anonymous,
            &PasteQuery {
                search: Some("sorting fixture".into()),
                sort: Some("created".into()),
                direction: Some("desc".into()),
                ..PasteQuery::default()
            },
            false,
        )
        .await
        .unwrap();
    assert_eq!(
        sorted_by_creation
            .items
            .iter()
            .map(|paste| paste.id.as_str())
            .collect::<Vec<_>>(),
        vec![
            newest_created.id.as_str(),
            middle_created.id.as_str(),
            oldest_created.id.as_str()
        ]
    );
    let sorted_by_modification = services
        .list_pastes(
            &anonymous,
            &PasteQuery {
                search: Some("sorting fixture".into()),
                sort: Some("modified".into()),
                direction: Some("desc".into()),
                ..PasteQuery::default()
            },
            false,
        )
        .await
        .unwrap();
    assert_eq!(
        sorted_by_modification
            .items
            .iter()
            .map(|paste| paste.id.as_str())
            .collect::<Vec<_>>(),
        vec![
            oldest_created.id.as_str(),
            newest_created.id.as_str(),
            middle_created.id.as_str()
        ]
    );

    for index in 0..35 {
        services
            .create_paste(&owner, &paste_input(&format!("page-{index:02}"), "public"))
            .await
            .unwrap();
    }
    let first_page = services
        .list_pastes(
            &anonymous,
            &PasteQuery {
                page: Some(1),
                page_size: Some(10),
                ..PasteQuery::default()
            },
            false,
        )
        .await
        .unwrap();
    let second_page = services
        .list_pastes(
            &anonymous,
            &PasteQuery {
                page: Some(2),
                page_size: Some(10),
                ..PasteQuery::default()
            },
            false,
        )
        .await
        .unwrap();
    assert_eq!(first_page.items.len(), 10);
    assert_eq!(second_page.items.len(), 10);
    assert!(first_page.total_items >= 36);
    assert_ne!(first_page.items[0].id, second_page.items[0].id);

    let expired = PasteInput {
        expires_at: Some(Some(racebin::time::unix_timestamp() + 3600)),
        ..paste_input("expired", "public")
    };
    let expired = services.create_paste(&owner, &expired).await.unwrap();
    sqlx::query("UPDATE pastes SET expires_at=$2 WHERE id=$1")
        .bind(&expired.id)
        .bind(racebin::time::unix_timestamp() - 1)
        .execute(repo.pool())
        .await
        .unwrap();
    assert!(services
        .get_paste(&anonymous, &expired.id)
        .await
        .unwrap()
        .is_none());

    let attachment_only = PasteInput {
        content: Some(String::new()),
        ..paste_input("cascade", "private")
    };
    let cascade = services
        .create_paste(&owner, &attachment_only)
        .await
        .unwrap();
    services
        .add_attachments(
            &owner,
            &cascade.id,
            &[attachment("file.txt", "stored-file", 4)],
            None,
        )
        .await
        .unwrap();
    let stored_attachment = services
        .get_source(&owner, &cascade.id)
        .await
        .unwrap()
        .unwrap()
        .attachments
        .into_iter()
        .next()
        .unwrap();
    let cascade_directory = repo.data_dir.join("attachments").join(&cascade.id);
    std::fs::create_dir_all(&cascade_directory).unwrap();
    let stored_path = cascade_directory.join(&stored_attachment.storage_key);
    std::fs::write(&stored_path, b"live").unwrap();
    assert_eq!(
        services
            .add_attachments(
                &owner,
                &cascade.id,
                &[attachment("stale.txt", "stale-file", 5)],
                Some(1),
            )
            .await
            .unwrap_err()
            .message,
        "Paste revision changed"
    );
    assert_eq!(
        services
            .delete_attachment(&owner, &cascade.id, stored_attachment.id, Some(1))
            .await
            .unwrap_err()
            .message,
        "Paste revision changed"
    );
    assert_eq!(
        services
            .delete_paste(&owner, &cascade.id, Some(1))
            .await
            .unwrap_err()
            .message,
        "Paste revision changed"
    );
    let unchanged = services
        .get_source(&owner, &cascade.id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(unchanged.revision, 2);
    assert_eq!(unchanged.attachments.len(), 1);
    assert_eq!(unchanged.attachments[0].filename, "file.txt");
    assert_eq!(std::fs::read(&stored_path).unwrap(), b"live");
    let attached = services
        .list_pastes(
            &owner,
            &PasteQuery {
                mine: Some(true),
                search: Some("file.txt".to_string()),
                content_kind: Some("text".to_string()),
                has_attachments: Some(true),
                min_reads: Some(0),
                max_reads: Some(0),
                min_size_bytes: Some(4),
                read_limit: Some("unlimited".to_string()),
                ..PasteQuery::default()
            },
            false,
        )
        .await
        .unwrap();
    assert_eq!(attached.items.len(), 1);
    assert_eq!(attached.items[0].attachment_count, 1);
    assert_eq!(
        attached.items[0].attachment_only_filename.as_deref(),
        Some("file.txt")
    );
    assert!(attached.items[0].size_bytes >= 4);
    assert!(services
        .delete_paste(&owner, &cascade.id, Some(2))
        .await
        .unwrap());
    assert!(!cascade_directory.exists());
    let file_count: i64 = sqlx::query_scalar("SELECT count(*) FROM attachments WHERE paste_id=$1")
        .bind(&cascade.id)
        .fetch_one(repo.pool())
        .await
        .unwrap();
    assert_eq!(file_count, 0);

    let cleanup_paste = services
        .create_paste(&owner, &paste_input("cleanup reconciliation", "private"))
        .await
        .unwrap();
    services
        .add_attachments(
            &owner,
            &cleanup_paste.id,
            &[attachment("kept.txt", "kept-storage", 4)],
            None,
        )
        .await
        .unwrap();
    let cleanup_directory = repo.data_dir.join("attachments").join(&cleanup_paste.id);
    std::fs::create_dir_all(&cleanup_directory).unwrap();
    std::fs::write(cleanup_directory.join("kept-storage"), b"kept").unwrap();
    std::fs::write(cleanup_directory.join("crashed-upload"), b"orphan").unwrap();
    let fresh_orphan_directory = repo.data_dir.join("attachments").join("fresh-orphan");
    std::fs::create_dir_all(&fresh_orphan_directory).unwrap();
    std::fs::write(fresh_orphan_directory.join("uncommitted"), b"uploading").unwrap();

    let orphaned = services
        .create_paste(
            &principal(invited.id, "invited-user", "user"),
            &paste_input("orphaned owner", "private"),
        )
        .await
        .unwrap();
    let (invited_session, _, _) = accounts::create_session(&repo, &invited, false, None)
        .await
        .unwrap();
    sqlx::query("DELETE FROM users WHERE id=$1")
        .bind(invited.id)
        .execute(repo.pool())
        .await
        .unwrap();
    let owner_after_delete: Option<i64> =
        sqlx::query_scalar("SELECT owner_id FROM pastes WHERE id=$1")
            .bind(orphaned.id)
            .fetch_one(repo.pool())
            .await
            .unwrap();
    assert_eq!(owner_after_delete, None);
    assert!(accounts::session_user(&repo, &invited_session)
        .await
        .unwrap()
        .is_none());

    let expiration_dir = repo.data_dir.join("attachments").join(&expired.id);
    std::fs::create_dir_all(&expiration_dir).unwrap();
    std::fs::write(expiration_dir.join("stale"), b"stale").unwrap();
    sqlx::query(
        "INSERT INTO sessions(user_id,token_hash,csrf_token,created_at,expires_at,last_used_at)
         VALUES(2,'expired-session','csrf',1,1,1)",
    )
    .execute(repo.pool())
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO password_reset_tokens(user_id,token_hash,created_by_user_id,created_at,expires_at)
         VALUES(2,'expired-reset',1,1,1)",
    )
    .execute(repo.pool())
    .await
    .unwrap();
    let cleanup_now = racebin::time::unix_timestamp();
    assert!(repo.purge_expired(cleanup_now).await.unwrap() >= 1);
    assert!(!expiration_dir.exists());
    assert!(cleanup_directory.join("kept-storage").exists());
    assert!(cleanup_directory.join("crashed-upload").exists());
    assert!(fresh_orphan_directory.exists());
    repo.purge_expired(cleanup_now + 3601).await.unwrap();
    assert!(!cleanup_directory.join("crashed-upload").exists());
    assert!(!fresh_orphan_directory.exists());

    let abandoned = services
        .create_paste_idempotent(
            &owner,
            &paste_input("abandoned multipart", "private"),
            None,
            "unkeyed-request",
            1,
        )
        .await
        .unwrap();
    assert!(matches!(
        abandoned,
        racebin::pastes::PasteCreation::Pending {
            ownership: racebin::pastes::CreationOwnership::Unkeyed,
            ..
        }
    ));
    let abandoned = abandoned.paste();
    assert!(services
        .get_paste(&owner, &abandoned.id)
        .await
        .unwrap()
        .is_none());
    sqlx::query("UPDATE pastes SET created_at=1 WHERE id=$1")
        .bind(&abandoned.id)
        .execute(repo.pool())
        .await
        .unwrap();
    repo.purge_expired(cleanup_now).await.unwrap();
    let abandoned_count: i64 = sqlx::query_scalar("SELECT count(*) FROM pastes WHERE id=$1")
        .bind(&abandoned.id)
        .fetch_one(repo.pool())
        .await
        .unwrap();
    assert_eq!(abandoned_count, 0);
    let expired_records: i64 = sqlx::query_scalar(
        "SELECT (SELECT count(*) FROM sessions WHERE token_hash='expired-session') +
                (SELECT count(*) FROM password_reset_tokens WHERE token_hash='expired-reset')",
    )
    .fetch_one(repo.pool())
    .await
    .unwrap();
    assert_eq!(expired_records, 0);

    let reset_key_scopes = vec!["paste:read".to_string()];
    let (_, reset_key_token) =
        api_keys::create(&repo, Some(2), "survives password reset", &reset_key_scopes)
            .await
            .unwrap();
    let old_reset = accounts::create_password_reset(&repo, 2, 1).await.unwrap();
    let reset = accounts::create_password_reset(&repo, 2, 1).await.unwrap();
    assert!(
        accounts::reset_password(&repo, &old_reset, "replacement password phrase")
            .await
            .is_err()
    );
    accounts::reset_password(&repo, &reset, "replacement password phrase")
        .await
        .unwrap();
    assert_eq!(
        accounts::create_session(&repo, &verified, false, None)
            .await
            .unwrap_err()
            .code,
        "invalid_credentials"
    );
    assert_eq!(
        accounts::set_verified_password(&repo, &verified, "stale replacement password")
            .await
            .unwrap_err()
            .code,
        "invalid_credentials"
    );
    assert!(accounts::session_user(&repo, &session_token)
        .await
        .unwrap()
        .is_none());
    assert!(
        accounts::verify_user(&repo, "paste-owner", "replacement password phrase")
            .await
            .unwrap()
            .is_some()
    );
    assert!(api_keys::authenticate(&repo, &reset_key_token)
        .await
        .unwrap()
        .is_some());
    assert!(
        accounts::reset_password(&repo, &reset, "another replacement phrase")
            .await
            .is_err()
    );

    let managed = accounts::admin_user(&repo, 2).await.unwrap().unwrap();
    assert_eq!(managed.username, "paste-owner");
    assert!(managed.paste_count > 0);
    assert!(managed.api_key_count > 0);
    assert!(
        accounts::list_admin_users(
            &repo,
            &accounts::AdminUserListQuery {
                password_change_required: None,
                image_hosting: None,
                file_hosting: None,
                search: None,
                role: None,
                enabled: None,
                sort: "username",
                descending: false,
                page: 1,
                page_size: 25,
            }
        )
        .await
        .unwrap()
        .items
        .len()
            >= 2
    );
    let first_user_page = accounts::list_admin_users(
        &repo,
        &accounts::AdminUserListQuery {
            password_change_required: None,
            image_hosting: None,
            file_hosting: None,
            search: None,
            role: None,
            enabled: None,
            sort: "username",
            descending: false,
            page: 1,
            page_size: 1,
        },
    )
    .await
    .unwrap();
    let second_user_page = accounts::list_admin_users(
        &repo,
        &accounts::AdminUserListQuery {
            password_change_required: None,
            image_hosting: None,
            file_hosting: None,
            search: None,
            role: None,
            enabled: None,
            sort: "username",
            descending: false,
            page: 2,
            page_size: 1,
        },
    )
    .await
    .unwrap();
    assert_eq!(first_user_page.total_items, second_user_page.total_items);
    assert_ne!(first_user_page.items[0].id, second_user_page.items[0].id);
    assert_eq!(
        accounts::list_admin_users(
            &repo,
            &accounts::AdminUserListQuery {
                password_change_required: None,
                image_hosting: None,
                file_hosting: None,
                search: Some("paste-owner"),
                role: Some("user"),
                enabled: Some(true),
                sort: "username",
                descending: false,
                page: 1,
                page_size: 25,
            },
        )
        .await
        .unwrap()
        .items
        .len(),
        1
    );

    let key_page = api_keys::list_page(
        &repo,
        &api_keys::ApiKeyListQuery {
            scope: Some("paste:read"),
            user_id: Some(2),
            include_privileged: true,
            search: Some("survives"),
            enabled: Some(true),
            sort: "name",
            descending: false,
            page: 1,
            page_size: 1,
        },
    )
    .await
    .unwrap();
    assert_eq!(key_page.total_items, 1);
    assert_eq!(
        key_page.items[0].owner_username.as_deref(),
        Some("paste-owner")
    );

    let summary = accounts::admin_summary(&repo).await.unwrap();
    assert!(summary.user_count >= 2);
    assert!(summary.paste_count > 0);
    assert!(summary.storage_bytes > 0);
    sqlx::query(
        "INSERT INTO audit_events(actor_user_id,actor_username,action,target_type,target_label,details,created_at)
         VALUES($1,$2,$3,$4,$5,$6,$7)",
    )
    .bind(1_i64).bind("administrator").bind("test.paginated").bind("user")
    .bind("paste-owner").bind("{}").bind(racebin::time::unix_timestamp())
    .execute(repo.pool()).await.unwrap();
    let audit_page = racebin::instance::audit::list_page(
        &repo,
        racebin::instance::audit::Filters {
            search: "paginated",
            ..Default::default()
        },
        1,
        1,
    )
    .await
    .unwrap();
    assert_eq!(audit_page.total_items, 1);
    assert_eq!(audit_page.items[0].action, "test.paginated");

    for index in 0..5 {
        assert!(accounts::reserve_login_attempt(
            &repo,
            "limited-account",
            &format!("account-client-{index}"),
        )
        .await
        .unwrap()
        .is_none());
    }
    assert!(
        accounts::reserve_login_attempt(&repo, "limited-account", "fresh-client")
            .await
            .unwrap()
            .is_some()
    );
    for index in 0..20 {
        assert!(accounts::reserve_login_attempt(
            &repo,
            &format!("address-account-{index}"),
            "limited-address",
        )
        .await
        .unwrap()
        .is_none());
    }
    assert!(
        accounts::reserve_login_attempt(&repo, "fresh-account", "limited-address")
            .await
            .unwrap()
            .is_some()
    );
    for _ in 0..20 {
        accounts::record_invitation_failure(&repo, "limited-invitation-address")
            .await
            .unwrap();
    }
    assert!(
        accounts::invitation_retry_after(&repo, "limited-invitation-address")
            .await
            .unwrap()
            .is_some()
    );
    for _ in 0..20 {
        accounts::record_password_reset_failure(&repo, "limited-reset-address")
            .await
            .unwrap();
    }
    assert!(
        accounts::password_reset_retry_after(&repo, "limited-reset-address")
            .await
            .unwrap()
            .is_some()
    );

    let refreshed = accounts::verify_user(&repo, "paste-owner", "replacement password phrase")
        .await
        .unwrap()
        .unwrap();
    for _ in 0..25 {
        accounts::create_session(&repo, &refreshed, false, None)
            .await
            .unwrap();
    }
    let capped_sessions: i64 =
        sqlx::query_scalar("SELECT count(*) FROM sessions WHERE user_id=2 AND expires_at>$1")
            .bind(racebin::time::unix_timestamp())
            .fetch_one(repo.pool())
            .await
            .unwrap();
    assert_eq!(capped_sessions, 20);

    accounts::delete_session(&repo, &session_token)
        .await
        .unwrap();
    assert!(accounts::session_user(&repo, &session_token)
        .await
        .unwrap()
        .is_none());

    let mut folder_transaction = repo.pool().begin().await.unwrap();
    for index in 0..racebin::limits::MAX_FOLDERS_PER_USER {
        let name = format!("bounded-folder-{index}");
        sqlx::query("INSERT INTO folders(owner_id,name,name_key,created_at) VALUES($1,$2,$3,$4)")
            .bind(2_i64)
            .bind(&name)
            .bind(&name)
            .bind(racebin::time::unix_timestamp())
            .execute(&mut *folder_transaction)
            .await
            .unwrap();
    }
    folder_transaction.commit().await.unwrap();
    let folder_limit = services
        .storage
        .paste_folders()
        .create(&owner, "one-folder-too-many")
        .await
        .unwrap_err();
    assert_eq!(folder_limit.code, "folder_limit");
    let uploads = repo.upload_folders();
    let folder = uploads.create(&owner, "bounded-folder-0").await.unwrap();
    assert!(uploads.create(&owner, "Bounded-Folder-0").await.is_err());
    assert!(repo
        .paste_folders()
        .delete(&owner, folder.id)
        .await
        .unwrap()
        .is_none());
    assert_eq!(uploads.list(&owner).await.unwrap().items.len(), 1);

    assert!(services
        .delete_paste(&owner, &unlisted.id, None)
        .await
        .unwrap());
}

async fn audit_contract(repo: &Database) {
    use racebin::instance::audit::{list_page, Action, Actor, Event, Filters};
    let now = racebin::time::unix_timestamp();
    let filters = Filters {
        search: "changed site",
        category: "instance",
        actor: "administrator",
        method: "session",
        outcome: "success",
        after: Some(now - 60),
        before: Some(now + 1),
        ..Default::default()
    };
    let page = list_page(repo, filters, 1, 25).await.unwrap();
    assert_eq!(page.total_items, 1);
    let changes: serde_json::Value = serde_json::from_str(&page.items[0].details).unwrap();
    assert_eq!(changes["site_name"]["after"], "Contract site");
    assert_eq!(changes["public_explore_enabled"]["before"], true);
    assert_eq!(changes.as_object().unwrap().len(), 2);
    let transfers = list_page(
        repo,
        Filters {
            involving: "paste-owner",
            action: "ownership.transferred",
            ..Default::default()
        },
        1,
        25,
    )
    .await
    .unwrap();
    assert_eq!(transfers.total_items, 2);
    assert_eq!(
        transfers.items[1].target_label.as_deref(),
        Some("paste-owner")
    );
    let actor = Actor::browser(Some(1), "192.0.2.1".into());
    Event::user(Action::Login, 1).record(repo, &actor).await;
    sqlx::query("UPDATE audit_events SET created_at=$1")
        .bind(now - 90 * 86400)
        .execute(repo.pool())
        .await
        .unwrap();
    Event::user(Action::Logout, 1).record(repo, &actor).await;
    repo.purge_expired(now).await.unwrap();
    let retained = list_page(repo, Filters::default(), 1, 25).await.unwrap();
    assert_eq!(retained.total_items, 4);
    assert_eq!(retained.items[0].action, "auth.logout");
    assert_eq!(retained.items[0].client_ip.as_deref(), Some("192.0.2.1"));
    assert!(retained.items.iter().all(|e| e.action != "auth.login"));
}
