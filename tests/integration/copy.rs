use super::*;

pub(super) async fn database_copy_contract(postgres_url: &str, data_dir: &Path) {
    let source_dir = data_dir.join("copy-source");
    std::fs::create_dir_all(&source_dir).unwrap();
    let source_url = sqlite_url(&source_dir);
    let source = Database::open(&source_url, &source_dir).await.unwrap();
    source.migrate().await.unwrap();
    insert_user(&source, 42, "copied-user", "admin").await;
    sqlx::query("UPDATE users SET last_login_at=1234 WHERE id=42")
        .execute(source.pool())
        .await
        .unwrap();
    sqlx::query("INSERT INTO folders(id,owner_id,name,name_key,created_at) VALUES(80,42,'Copied folder','copied folder',1)")
        .execute(source.pool())
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO pastes(id,owner_id,folder_id,title,content,content_kind,language,visibility,created_at,read_count,read_limit)
         VALUES('copied-paste',42,80,'copied','body','text','plaintext','private',1,0,NULL)",
    )
    .execute(source.pool())
    .await
    .unwrap();
    sqlx::query("UPDATE pastes SET modified_at=2 WHERE id='copied-paste'")
        .execute(source.pool())
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO password_reset_tokens(user_id,token_hash,created_by_user_id,created_at,expires_at)
         VALUES(42,'reset-hash',42,1,9999999999)",
    )
    .execute(source.pool())
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO pastes(id,owner_id,title,content,content_kind,language,visibility,created_at,read_count,read_limit)
         VALUES('copied-rich',42,'script','**ADA**  \nHello.','markdown','plaintext','private',1,0,NULL)",
    )
    .execute(source.pool())
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO sessions(id,user_id,token_hash,csrf_token,created_at,expires_at,last_used_at)
         VALUES(60,42,'session-hash','csrf',1,9999999999,1)",
    )
    .execute(source.pool())
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO invitations(
            id,token_hash,token,created_by_user_id,comment,created_at,expires_at,redeemed,redeemed_at,redeemed_by_user_id,revoked
         ) VALUES(61,'invitation-hash','copy-token',42,'Copied invitation',1,9999999999,1,2,42,0)",
    )
    .execute(source.pool())
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO api_keys(id,user_id,name,token_prefix,token_hash,created_at,enabled)
         VALUES(62,42,'copied key','prefix','key-hash',1,1)",
    )
    .execute(source.pool())
    .await
    .unwrap();
    sqlx::query("INSERT INTO api_key_scopes(api_key_id,scope) VALUES(62,'paste:read')")
        .execute(source.pool())
        .await
        .unwrap();
    let attachment_dir = source_dir.join("attachments/copied-paste");
    std::fs::create_dir_all(&attachment_dir).unwrap();
    std::fs::write(attachment_dir.join("stored"), b"data").unwrap();
    sqlx::query(
        "INSERT INTO attachments(id,paste_id,sort_order,filename,storage_key,size_bytes)
         VALUES(70,'copied-paste',0,'file.txt','stored',4)",
    )
    .execute(source.pool())
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO folders(id,owner_id,name,name_key,created_at,library)
         VALUES(81,42,'Copied folder','copied folder',1,'upload')",
    )
    .execute(source.pool())
    .await
    .unwrap();
    let originals = source_dir.join("uploads/originals");
    std::fs::create_dir_all(&originals).unwrap();
    std::fs::write(originals.join("abcdeabcdeabcdeabcdeabcdeabcdeab"), b"test").unwrap();
    sqlx::query(
        "INSERT INTO uploads(id,owner_id,folder_id,kind,filename,title,media_type,size_bytes,
                             storage_key,visibility,created_at,updated_at)
         VALUES ('example',42,81,'file','example.txt','','application/octet-stream',4,
                 'abcdeabcdeabcdeabcdeabcdeabcdeab','private',1,1)",
    )
    .execute(source.pool())
    .await
    .unwrap();
    sqlx::query("INSERT INTO audit_events(actor_user_id,actor_username,actor_api_key_id,action,target_type,created_at,actor_key_name,method,client_ip,affected_user_id,group_id)
    VALUES(42,'copied-user',62,'user.bulk_action','user',1,'copied key','api_key','192.0.2.1',42,'batch')")
        .execute(source.pool()).await.unwrap();
    drop(source);

    copy_database(&source_url, postgres_url, &source_dir)
        .await
        .unwrap();
    let destination = Database::open(postgres_url, &source_dir).await.unwrap();
    let copied:i64=sqlx::query_scalar("SELECT count(*) FROM audit_events WHERE actor_key_name='copied key' AND affected_user_id=42 AND group_id='batch' AND method='api_key' AND client_ip='192.0.2.1'").fetch_one(destination.pool()).await.unwrap();
    assert_eq!(copied, 1);
    assert_eq!(
        sqlx::query_scalar::<_, String>("SELECT filename FROM uploads WHERE id='example'")
            .fetch_one(destination.pool())
            .await
            .unwrap(),
        "example.txt"
    );
    let copied: (i64, String) = sqlx::query_as("SELECT id,username FROM users")
        .fetch_one(destination.pool())
        .await
        .unwrap();
    assert_eq!(copied, (42, "copied-user".to_string()));
    let last_login: Option<i64> = sqlx::query_scalar("SELECT last_login_at FROM users WHERE id=42")
        .fetch_one(destination.pool())
        .await
        .unwrap();
    assert_eq!(last_login, Some(1234));
    for table in [
        "folders",
        "sessions",
        "password_reset_tokens",
        "invitations",
        "api_keys",
        "api_key_scopes",
        "pastes",
        "attachments",
    ] {
        let count: i64 =
            sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT count(*) FROM {table}")))
                .fetch_one(destination.pool())
                .await
                .unwrap();
        assert_eq!(
            count,
            if matches!(table, "pastes" | "folders") {
                2
            } else {
                1
            },
            "{table}"
        );
    }
    let rich_document: String =
        sqlx::query_scalar("SELECT content FROM pastes WHERE id='copied-rich'")
            .fetch_one(destination.pool())
            .await
            .unwrap();
    assert!(rich_document.contains("**ADA**"));
    let invitation_redeemer: Option<i64> =
        sqlx::query_scalar("SELECT redeemed_by_user_id FROM invitations WHERE id=61")
            .fetch_one(destination.pool())
            .await
            .unwrap();
    assert_eq!(invitation_redeemer, Some(42));
    let invitation_token: Option<String> =
        sqlx::query_scalar("SELECT token FROM invitations WHERE id=61")
            .fetch_one(destination.pool())
            .await
            .unwrap();
    assert_eq!(invitation_token.as_deref(), Some("copy-token"));
    let invitation_metadata: (Option<String>, i64, Option<i64>) =
        sqlx::query_as("SELECT comment,created_at,redeemed_at FROM invitations WHERE id=61")
            .fetch_one(destination.pool())
            .await
            .unwrap();
    assert_eq!(
        invitation_metadata,
        (Some("Copied invitation".to_string()), 1, Some(2))
    );
    let copied_folder: Option<i64> =
        sqlx::query_scalar("SELECT folder_id FROM pastes WHERE id='copied-paste'")
            .fetch_one(destination.pool())
            .await
            .unwrap();
    assert_eq!(copied_folder, Some(80));
    let copied_modification: Option<i64> =
        sqlx::query_scalar("SELECT modified_at FROM pastes WHERE id='copied-paste'")
            .fetch_one(destination.pool())
            .await
            .unwrap();
    assert_eq!(copied_modification, Some(2));
    let next_user: i64 = sqlx::query_scalar(
        "INSERT INTO users(username,password_hash,role,created_at)
         VALUES('after-copy','hash','user',1) RETURNING id",
    )
    .fetch_one(destination.pool())
    .await
    .unwrap();
    assert!(next_user > 42);
    let next_folder: i64 = sqlx::query_scalar(
        "INSERT INTO folders(owner_id,name,name_key,created_at) VALUES(42,'After copy','after copy',1) RETURNING id",
    )
    .fetch_one(destination.pool())
    .await
    .unwrap();
    assert!(next_folder > 81);
    let library: String = sqlx::query_scalar(
        "SELECT f.library FROM uploads u JOIN folders f ON f.id=u.folder_id WHERE u.id='example'",
    )
    .fetch_one(destination.pool())
    .await
    .unwrap();
    assert_eq!(library, "upload");
    let next_paste: String = sqlx::query_scalar(
        "INSERT INTO pastes(id,title,content,content_kind,language,visibility,created_at,read_count,read_limit)
         VALUES('after-copy','','','text','plaintext','public',1,0,NULL) RETURNING id",
    )
    .fetch_one(destination.pool())
    .await
    .unwrap();
    assert_eq!(next_paste, "after-copy");
    let next_session: i64 = sqlx::query_scalar(
        "INSERT INTO sessions(user_id,token_hash,csrf_token,created_at,expires_at,last_used_at)
         VALUES(42,'after-copy-session','csrf',1,9999999999,1) RETURNING id",
    )
    .fetch_one(destination.pool())
    .await
    .unwrap();
    assert!(next_session > 60);
    let next_invite: i64 = sqlx::query_scalar(
        "INSERT INTO invitations(token_hash,created_by_user_id,created_at,expires_at,redeemed,revoked)
         VALUES('after-copy-invitation',42,1,9999999999,0,0) RETURNING id",
    )
    .fetch_one(destination.pool())
    .await
    .unwrap();
    assert!(next_invite > 61);
    let next_key: i64 = sqlx::query_scalar(
        "INSERT INTO api_keys(user_id,name,token_prefix,token_hash,created_at,enabled)
         VALUES(42,'after copy','after-prefix','after-key-hash',1,1)
         RETURNING id",
    )
    .fetch_one(destination.pool())
    .await
    .unwrap();
    assert!(next_key > 62);
    let next_attachment: i64 = sqlx::query_scalar(
        "INSERT INTO attachments(paste_id,sort_order,filename,storage_key,size_bytes)
         VALUES('copied-paste',1,'after.txt','after-store',1) RETURNING id",
    )
    .fetch_one(destination.pool())
    .await
    .unwrap();
    assert!(next_attachment > 70);
    let error = copy_database(&source_url, postgres_url, &source_dir)
        .await
        .unwrap_err();
    assert!(error.contains("not empty"));
    sqlx::query(
        "TRUNCATE audit_events,instance_settings,attachments,pastes,folders,api_key_scopes,api_keys,password_reset_tokens,sessions,invitations,users
         RESTART IDENTITY CASCADE",
    )
    .execute(destination.pool())
    .await
    .unwrap();
    drop(destination);

    let missing_dir = data_dir.join("missing-source");
    std::fs::create_dir_all(&missing_dir).unwrap();
    let missing_url = sqlite_url(&missing_dir);
    let missing = Database::open(&missing_url, &missing_dir).await.unwrap();
    missing.migrate().await.unwrap();
    insert_user(&missing, 1, "missing-owner", "user").await;
    sqlx::query(
        "INSERT INTO pastes(id,owner_id,title,content,content_kind,language,visibility,created_at,read_count,read_limit)
         VALUES('missing-attachment',1,'','','text','plaintext','private',1,0,NULL)",
    )
    .execute(missing.pool())
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO attachments(id,paste_id,sort_order,filename,storage_key,size_bytes)
         VALUES(1,'missing-attachment',0,'missing.txt','not-on-disk',4)",
    )
    .execute(missing.pool())
    .await
    .unwrap();
    drop(missing);
    assert!(copy_database(&missing_url, postgres_url, &missing_dir)
        .await
        .unwrap_err()
        .contains("is missing"));

    let invalid_dir = data_dir.join("invalid-source");
    std::fs::create_dir_all(&invalid_dir).unwrap();
    let invalid_url = sqlite_url(&invalid_dir);
    let invalid = Database::open(&invalid_url, &invalid_dir).await.unwrap();
    invalid.migrate().await.unwrap();
    let mut connection = invalid.pool().acquire().await.unwrap();
    sqlx::query("PRAGMA ignore_check_constraints=ON")
        .execute(&mut *connection)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO users(id,username,password_hash,role,enabled,password_change_required,created_at)
         VALUES(1,'valid-before-failure','hash','user',1,0,1),
               (2,'invalid-role','hash','invalid',1,0,1)",
    )
    .execute(&mut *connection)
    .await
    .unwrap();
    drop(connection);
    drop(invalid);
    assert!(copy_database(&invalid_url, postgres_url, &invalid_dir)
        .await
        .is_err());
    let destination = Database::open(postgres_url, data_dir).await.unwrap();
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM users")
        .fetch_one(destination.pool())
        .await
        .unwrap();
    assert_eq!(count, 0, "failed copy must roll back all inserted rows");
}
