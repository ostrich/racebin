use super::*;
use actix_web::{test, web, App};
use racebin::http::configure;
use serde_json::{json, Value};

pub(super) async fn contract(db: Database) {
    insert_user(&db, 9898, "upload-user", "user").await;
    racebin::instance::settings::initialize(&db, &racebin::args::ARGS)
        .await
        .unwrap();
    let services = PasteService::new(db.clone());
    let app = test::init_service(
        App::new()
            .app_data(web::Data::new(services))
            .configure(configure),
    )
    .await;
    let (_, key) = api_keys::create(
        &db,
        Some(9898),
        "uploads",
        &[
            "upload:write".into(),
            "upload:list".into(),
            "upload:read".into(),
            "upload:delete".into(),
        ],
    )
    .await
    .unwrap();
    let auth = ("Authorization", format!("Bearer {key}"));
    let send = |kind: &str, bytes: Vec<u8>, key: &str| {
        test::TestRequest::post()
            .uri(&format!(
                "/api/v1/uploads?kind={kind}&filename=sample%20file.txt"
            ))
            .insert_header(auth.clone())
            .insert_header(("Content-Type", "application/octet-stream"))
            .insert_header(("Idempotency-Key", key.to_owned()))
            .insert_header(("Accept", "application/json"))
            .set_payload(bytes)
            .to_request()
    };
    let file = || send("file", b"hello".to_vec(), "same-request");
    assert_eq!(test::call_service(&app, file()).await.status(), 403);
    sqlx::query("UPDATE users SET file_hosting=1, upload_quota_bytes=5 WHERE id=9898")
        .execute(db.pool())
        .await
        .unwrap();
    assert_eq!(
        test::call_service(&app, send("image", vec![1], "not-granted"))
            .await
            .status(),
        403
    );
    let (a, b) = futures::join!(
        test::call_service(&app, file()),
        test::call_service(&app, file())
    );
    assert_eq!((a.status().as_u16(), b.status().as_u16()), (201, 201));
    let data: Value = test::read_body_json(a).await;
    assert_eq!(test::read_body_json::<Value, _>(b).await["id"], data["id"]);
    assert_eq!(
        test::call_service(&app, send("file", vec![2], "over-quota"))
            .await
            .status(),
        409
    );
    let url = data["direct_url"].as_str().unwrap();
    assert!(url.ends_with("/sample%20file.txt"));
    assert_eq!(data["download_url"], url);
    let get = || test::TestRequest::get().uri(url);
    let partial = test::call_service(
        &app,
        get().insert_header(("Range", "bytes=1-2")).to_request(),
    )
    .await;
    assert_eq!(partial.status(), 206);
    assert_eq!(test::read_body(partial).await, "el");
    sqlx::query(
        "UPDATE users SET file_hosting=0,image_hosting=1,upload_quota_bytes=100000 WHERE id=9898",
    )
    .execute(db.pool())
    .await
    .unwrap();
    assert_eq!(test::call_service(&app, file()).await.status(), 403);
    assert_eq!(
        test::call_service(&app, get().to_request()).await.status(),
        200
    );
    let list: Value = test::call_and_read_body_json(
        &app,
        test::TestRequest::get()
            .uri("/api/v1/uploads?kind=file")
            .insert_header(auth.clone())
            .to_request(),
    )
    .await;
    assert_eq!(list["pagination"]["total_items"], 1, "{list}");
    let path = format!("/api/v1/uploads/{}", data["id"].as_str().unwrap());
    let patch = || {
        test::TestRequest::patch()
            .uri(&path)
            .insert_header(auth.clone())
            .insert_header(("If-Match", data["etag"].as_str().unwrap()))
            .set_json(json!({"visibility":"private"}))
            .to_request()
    };
    let (_, unprivileged) =
        api_keys::create(&db, Some(9898), "no private read", &["paste:read".into()])
            .await
            .unwrap();
    let updated: Value = test::call_and_read_body_json(&app, patch()).await;
    assert_eq!(test::call_service(&app, patch()).await.status(), 412);
    assert_eq!(
        test::call_service(
            &app,
            get()
                .insert_header(("Authorization", format!("Bearer {unprivileged}")))
                .to_request()
        )
        .await
        .status(),
        404
    );
    let denied = test::TestRequest::get()
        .uri("/api/v1/admin/uploads")
        .insert_header(auth.clone())
        .to_request();
    assert_eq!(test::call_service(&app, denied).await.status(), 403);
    assert_eq!(
        test::call_service(&app, get().to_request()).await.status(),
        404
    );
    assert_eq!(
        test::call_service(&app, get().insert_header(auth.clone()).to_request())
            .await
            .status(),
        200
    );
    assert_eq!(
        test::call_service(
            &app,
            test::TestRequest::delete()
                .uri(&path)
                .insert_header(auth.clone())
                .insert_header(("If-Match", updated["etag"].as_str().unwrap()))
                .to_request()
        )
        .await
        .status(),
        204
    );
    assert!(
        test::call_service(&app, send("image", b"<svg/>".to_vec(), "bad-image"))
            .await
            .status()
            .is_client_error()
    );
    let mut bytes = std::io::Cursor::new(Vec::new());
    image::DynamicImage::new_rgb8(3, 2)
        .write_to(&mut bytes, image::ImageFormat::Png)
        .unwrap();
    let png = bytes.into_inner();
    let image: Value =
        test::call_and_read_body_json(&app, send("image", png.clone(), "good-image")).await;
    assert_eq!(image["width"], 3, "{image}");
    let id = image["id"].as_str().unwrap();
    let public_name = format!("{id}.png");
    assert_eq!(image["filename"], "sample file.txt");
    assert!(image["download_url"]
        .as_str()
        .unwrap()
        .ends_with(&format!("/f/{public_name}")));
    let metadata = || test::TestRequest::get().uri(&format!("/api/v1/uploads/{id}"));
    for request in [
        metadata().to_request(),
        metadata()
            .insert_header(("Authorization", format!("Bearer {unprivileged}")))
            .to_request(),
    ] {
        let shared: Value = test::call_and_read_body_json(&app, request).await;
        assert_eq!(shared["filename"], public_name);
        assert!(!shared.to_string().contains("sample"));
    }
    let library: Value = test::call_and_read_body_json(
        &app,
        test::TestRequest::get()
            .uri("/api/v1/uploads?q=sample")
            .insert_header(auth.clone())
            .to_request(),
    )
    .await;
    assert_eq!(library["items"][0]["filename"], "sample file.txt");
    for path in [format!("/f/{id}/sample%20file.txt"), format!("/f/{id}.txt")] {
        let request = test::TestRequest::get().uri(&path).to_request();
        assert_eq!(test::call_service(&app, request).await.status(), 404);
    }
    let key: String = sqlx::query_scalar("SELECT storage_key FROM uploads WHERE owner_id=9898")
        .fetch_one(db.pool())
        .await
        .unwrap();
    let thumb = db.data_dir.join("uploads/thumbnails").join(&key);
    std::fs::remove_file(&thumb).unwrap();
    for field in ["direct_url", "thumbnail_url", "download_url"] {
        let resp = test::call_service(
            &app,
            test::TestRequest::get()
                .uri(image[field].as_str().unwrap())
                .to_request(),
        )
        .await;
        assert_eq!(resp.status(), 200);
        let disposition = resp
            .headers()
            .get("content-disposition")
            .unwrap()
            .to_str()
            .unwrap();
        assert!(disposition.contains(&public_name), "{disposition}");
        assert!(!disposition.contains("sample"));
        assert_eq!(
            disposition.starts_with("attachment"),
            field == "download_url"
        );
        if field != "thumbnail_url" {
            assert_eq!(test::read_body(resp).await.as_ref(), png)
        }
    }

    assert!(thumb.exists());
    folder_contract(&db, &auth, &image, &png).await;
    let now = racebin::time::unix_timestamp();
    sqlx::query("UPDATE uploads SET expires_at=$1 WHERE owner_id=9898")
        .bind(now)
        .execute(db.pool())
        .await
        .unwrap();
    assert_eq!(
        test::call_service(
            &app,
            test::TestRequest::get()
                .uri(image["direct_url"].as_str().unwrap())
                .to_request()
        )
        .await
        .status(),
        404
    );
    db.purge_expired(now).await.unwrap();
    assert!(!thumb.exists());
    assert!(!db.data_dir.join("uploads/originals").join(key).exists());
}

async fn folder_contract(db: &Database, auth: &(&'static str, String), image: &Value, png: &[u8]) {
    let app = test::init_service(
        App::new()
            .app_data(web::Data::new(PasteService::new(db.clone())))
            .configure(configure),
    )
    .await;
    let get = |path: &str| {
        test::TestRequest::get()
            .uri(path)
            .insert_header(auth.clone())
            .to_request()
    };
    let folders = "/api/v1/upload-folders";
    let uploads = "/api/v1/uploads";
    let create = || {
        test::TestRequest::post()
            .uri(folders)
            .insert_header(auth.clone())
            .set_json(json!({"name":"Art"}))
            .to_request()
    };
    let folder: Value = test::call_and_read_body_json(&app, create()).await;
    let id = folder["id"].as_i64().unwrap();
    let path = format!("{folders}/{id}");
    assert_eq!(test::call_service(&app, create()).await.status(), 409);
    let renamed: Value = test::call_and_read_body_json(
        &app,
        test::TestRequest::patch()
            .uri(&path)
            .insert_header(auth.clone())
            .set_json(json!({"name":"Examples"}))
            .to_request(),
    )
    .await;
    assert_eq!(renamed["name"], "Examples");
    let (_, list_key) = api_keys::create(db, Some(9898), "list only", &["upload:list".into()])
        .await
        .unwrap();
    let list_auth = ("Authorization", format!("Bearer {list_key}"));
    assert_eq!(
        test::call_service(
            &app,
            test::TestRequest::delete()
                .uri(&path)
                .insert_header(list_auth)
                .to_request()
        )
        .await
        .status(),
        403
    );
    assert_eq!(
        test::call_service(&app, get("/api/v1/folders"))
            .await
            .status(),
        403
    );
    let paste_id: i64 = sqlx::query_scalar(
        "INSERT INTO folders(owner_id,name,name_key,created_at)
         VALUES(9898,'Examples','examples',1) RETURNING id",
    )
    .fetch_one(db.pool())
    .await
    .unwrap();
    insert_user(db, 9899, "another-uploader", "user").await;
    let foreign: i64 = sqlx::query_scalar(
        "INSERT INTO folders(owner_id,name,name_key,created_at,library)
         VALUES(9899,'Other','other',1,'upload') RETURNING id",
    )
    .fetch_one(db.pool())
    .await
    .unwrap();
    sqlx::query("UPDATE users SET file_hosting=1 WHERE id=9898")
        .execute(db.pool())
        .await
        .unwrap();
    let upload = |folder: i64| {
        test::TestRequest::post()
            .uri(&format!(
                "{uploads}?kind=file&filename=test.txt&folder_id={folder}"
            ))
            .insert_header(auth.clone())
            .insert_header(("Content-Type", "application/octet-stream"))
            .insert_header(("Idempotency-Key", "file-in-folder"))
            .set_payload("hello")
            .to_request()
    };
    for invalid in [paste_id, foreign] {
        assert_eq!(
            test::call_service(&app, upload(invalid)).await.status(),
            404
        );
        assert_eq!(
            test::call_service(&app, get(&format!("{uploads}?folder_id={invalid}")))
                .await
                .status(),
            404
        );
    }
    let file: Value = test::call_and_read_body_json(&app, upload(id)).await;
    assert_eq!(file["folder_id"], id, "{file}");
    assert_eq!(
        test::call_service(&app, upload(foreign)).await.status(),
        409
    );
    let image_path = format!("{uploads}/{}", image["id"].as_str().unwrap());
    let patch = |folder: Value, etag: &Value| {
        test::TestRequest::patch()
            .uri(&image_path)
            .insert_header(auth.clone())
            .insert_header(("If-Match", etag.as_str().unwrap().to_string()))
            .set_json(json!({"folder_id":folder}))
            .to_request()
    };
    let filed: Value = test::call_and_read_body_json(&app, patch(json!(id), &image["etag"])).await;
    assert_eq!(filed["folder_id"], id);
    let public: Value =
        test::call_and_read_body_json(&app, test::TestRequest::get().uri(&image_path).to_request())
            .await;
    assert!(public.get("folder_id").is_none());
    let unfiled: Value =
        test::call_and_read_body_json(&app, patch(Value::Null, &filed["etag"])).await;
    assert!(unfiled["folder_id"].is_null());
    let move_to = |ids: Value, folder: Value| {
        test::TestRequest::patch()
            .uri(uploads)
            .insert_header(auth.clone())
            .set_json(json!({"ids":ids,"folder_id":folder}))
            .to_request()
    };
    assert_eq!(
        test::call_service(&app, move_to(json!([image["id"], "missing"]), json!(id)))
            .await
            .status(),
        404
    );
    let remaining: Value =
        test::call_and_read_body_json(&app, get("/api/v1/uploads?unfiled=true")).await;
    assert_eq!(remaining["items"][0]["etag"], unfiled["etag"]);
    let ids = json!([image["id"], file["id"]]);
    let moved: Value = test::call_and_read_body_json(&app, move_to(ids, json!(id))).await;
    assert_eq!(moved["uploads"].as_array().unwrap().len(), 2);
    let current: Value = test::call_and_read_body_json(&app, get(&image_path)).await;
    assert_eq!(current["etag"], moved["uploads"][0]["etag"]);
    assert_eq!(current["direct_url"], image["direct_url"]);
    assert_eq!(current["visibility"], image["visibility"]);
    assert_eq!(
        test::call_service(&app, patch(Value::Null, &unfiled["etag"]))
            .await
            .status(),
        412
    );
    let filtered: Value =
        test::call_and_read_body_json(&app, get(&format!("{uploads}?kind=file&folder_id={id}")))
            .await;
    assert_eq!(filtered["pagination"]["total_items"], 1);
    assert_eq!(
        test::call_service(&app, get(&format!("{uploads}?unfiled=true&folder_id={id}")))
            .await
            .status(),
        400
    );
    let counts: Value = test::call_and_read_body_json(&app, get(folders)).await;
    assert_eq!(counts["items"][0]["upload_count"], 2);
    assert_eq!(counts["unfiled_count"], 0);
    sqlx::query("UPDATE uploads SET expires_at=1 WHERE kind='file' AND owner_id=9898")
        .execute(db.pool())
        .await
        .unwrap();
    let counts: Value = test::call_and_read_body_json(&app, get(folders)).await;
    assert_eq!(counts["total_count"], 1);
    let deleted: Value = test::call_and_read_body_json(
        &app,
        test::TestRequest::delete()
            .uri(&path)
            .insert_header(auth.clone())
            .to_request(),
    )
    .await;
    let after: Value = test::call_and_read_body_json(&app, get(&image_path)).await;
    assert!(after["folder_id"].is_null());
    assert!(deleted["uploads"]
        .as_array()
        .unwrap()
        .iter()
        .any(|r| r["etag"] == after["etag"]));
    assert_eq!(
        test::call_and_read_body(&app, get(image["direct_url"].as_str().unwrap()))
            .await
            .as_ref(),
        png
    );
}
