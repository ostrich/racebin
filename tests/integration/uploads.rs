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
    let key: String = sqlx::query_scalar("SELECT storage_key FROM uploads WHERE owner_id=9898")
        .fetch_one(db.pool())
        .await
        .unwrap();
    let thumb = db.data_dir.join("uploads/thumbnails").join(&key);
    std::fs::remove_file(&thumb).unwrap();
    for field in ["direct_url", "thumbnail_url"] {
        let resp = test::call_service(
            &app,
            test::TestRequest::get()
                .uri(image[field].as_str().unwrap())
                .to_request(),
        )
        .await;
        assert_eq!(resp.status(), 200);
        if field == "direct_url" {
            assert_eq!(test::read_body(resp).await.as_ref(), png)
        }
    }

    assert!(thumb.exists());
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
