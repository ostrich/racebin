use super::*;

pub(crate) fn routes(config: &mut web::ServiceConfig) {
    for path in [
        "/i/{id:[0-9a-f]+}.{ext}",
        "/t/{id}.png",
        "/f/{id:[0-9a-f]+}.{ext}",
        "/f/{id}/{filename}",
    ] {
        config.service(
            web::resource(path)
                .route(web::get().to(deliver))
                .route(web::head().to(deliver)),
        );
    }
}

#[derive(Deserialize)]
struct DeliveryPath {
    filename: Option<String>,
}
async fn deliver(
    params: web::Path<DeliveryPath>,
    req: HttpRequest,
    services: web::Data<PasteService>,
) -> HttpResponse {
    let p = attempt!(principal(&services, &req).await);
    let db = &services.storage;
    let id = req.match_info().get("id").unwrap_or_default();
    let upload = attempt!(domain::read(db, &p, id).await.map_err(domain_error));
    let thumbnail = req.path().starts_with("/t/");
    let download = req.path().starts_with("/f/");
    let filename = if let Some(name) = params.into_inner().filename {
        if upload.kind != "file" || name != upload.filename {
            return domain_error(domain::missing());
        }
        name
    } else {
        if upload.kind != "image"
            || (!thumbnail && req.match_info().get("ext") != Some(extension(&upload)))
        {
            return domain_error(domain::missing());
        }
        if thumbnail {
            format!("{id}.png")
        } else {
            image_filename(&upload)
        }
    };
    let path = attempt!(if thumbnail {
        domain::storage::thumbnail(db, &upload).await
    } else {
        domain::storage::path(&db.data_dir, &upload.storage_key, false)
    }
    .map_err(domain_error));
    let file = match NamedFile::open(path) {
        Ok(file) => file,
        Err(_) => return domain_error(domain::missing()),
    };
    let mime = if download {
        "application/octet-stream"
    } else if thumbnail {
        "image/png"
    } else {
        upload.media_type.as_str()
    };
    let Ok(content_type) = mime.parse() else {
        return internal("Invalid upload type");
    };
    let disposition = if download {
        header::DispositionType::Attachment
    } else {
        header::DispositionType::Inline
    };
    let mut response = file
        .set_content_type(content_type)
        .set_content_disposition(header::ContentDisposition {
            disposition,
            parameters: vec![header::DispositionParam::Filename(filename)],
        })
        .into_response(&req);
    let headers = response.headers_mut();
    headers.insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static(if upload.visibility == "private" {
            "private, no-store"
        } else {
            "no-cache, must-revalidate"
        }),
    );
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        header::HeaderValue::from_static("default-src 'none'; sandbox; frame-ancestors 'none'"),
    );
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        header::HeaderValue::from_static("nosniff"),
    );
    headers.insert(
        header::CONTENT_ENCODING,
        header::HeaderValue::from_static("identity"),
    );
    response
}
