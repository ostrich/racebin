use super::*;

#[derive(Default, Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in=Query)]
#[serde(deny_unknown_fields)]
pub(crate) struct RawUpload {
    kind: Option<String>,
    filename: Option<String>,
    #[param(value_type = Option<i64>, minimum = 1)]
    folder_id: Option<String>,
    title: Option<String>,
    visibility: Option<String>,
    #[param(format=DateTime)]
    expires_at: Option<String>,
}
#[derive(Deserialize, utoipa::ToSchema)]
#[allow(dead_code)]
#[serde(deny_unknown_fields)]
struct UploadForm {
    /// Exactly one binary part.
    #[schema(value_type=Object)]
    file: String,
    /// image or file
    kind: String,
    #[schema(minimum = 1)]
    folder_id: Option<i64>,
    title: Option<String>,
    visibility: Option<String>,
    #[schema(format=DateTime)]
    expires_at: Option<String>,
}
async fn stage(services: &PasteService, name: &str) -> Result<StagedUpload, HttpResponse> {
    let filename = attachments::sanitize_upload_filename(name);
    if filename.is_empty() {
        return Err(invalid("A valid filename is required"));
    }
    StagedUpload::stage_in(
        &services.storage.data_dir.join("uploads"),
        services.storage.upload_leases(),
        filename,
    )
    .await
    .map_err(|e| internal(e.to_string()))
}
async fn multipart(
    req: &HttpRequest,
    services: &PasteService,
    payload: web::Payload,
    policy: &domain::Hosting,
) -> Result<(RawUpload, StagedUpload), HttpResponse> {
    if !req.query_string().is_empty() {
        return Err(invalid("Use multipart fields only"));
    }
    let mut fields = Multipart::new(req.headers(), payload);
    let mut form = RawUpload::default();
    let mut file = None;
    let max = if policy.file_hosting {
        policy.file_limit_mib
    } else {
        0
    }
    .max(if policy.image_hosting {
        policy.image_limit_mib
    } else {
        0
    });
    if max == 0 {
        return Err(domain_error(crate::domain_error::DomainError::forbidden(
            "Hosting is disabled",
        )));
    }
    while let Some(mut field) = fields.try_next().await.map_err(invalid)? {
        let slot = match field.name() {
            Some("file") if file.is_none() => {
                let filename = field
                    .content_disposition()
                    .and_then(|v| v.get_filename())
                    .ok_or_else(|| invalid("Missing filename"))?;
                let mut staged = stage(services, filename).await?;
                let limit = match &form.kind {
                    Some(kind) => policy.limit(kind).map_err(domain_error)?,
                    None => max as usize * 1024 * 1024,
                };
                stream_upload(&mut field, &mut staged, limit).await?;
                file = Some(staged);
                continue;
            }
            Some("kind") => &mut form.kind,
            Some("folder_id") => &mut form.folder_id,
            Some("title") => &mut form.title,
            Some("visibility") => &mut form.visibility,
            Some("expires_at") => &mut form.expires_at,
            _ => return Err(invalid("Unknown or repeated field")),
        };
        if slot.is_some()
            || field
                .content_disposition()
                .and_then(|v| v.get_filename())
                .is_some()
        {
            return Err(invalid("Invalid metadata part"));
        }
        let bytes = field
            .bytes(2048)
            .await
            .map_err(|_| invalid("Metadata field too large"))?
            .map_err(invalid)?;
        *slot = Some(String::from_utf8(bytes.to_vec()).map_err(invalid)?);
    }
    Ok((form, file.ok_or_else(|| invalid("A file is required"))?))
}

#[utoipa::path(
    post,
    path = "/uploads",
    tag = "uploads",
    description = "One file per request. Multipart uses form fields only. Binary uploads require kind and filename query parameters. Accept text/plain for the direct URL. Idempotency keys are scoped to the owner while the upload exists.",
    params(RawUpload,("Idempotency-Key" = Option<String>,Header),("X-CSRF-Token" = Option<String>,Header)),
    request_body(content((UploadForm = "multipart/form-data"),(Object = "application/octet-stream"))),
    responses(
        (status = 201, description = "Success", content((UploadResource = "application/json"),(String = "text/plain")), headers(("ETag" = String),("Location" = String),("Idempotency-Replayed" = bool))),
        (status = 400, description = "Invalid request", body = crate::http::errors::ProblemDetails),
        (status = 401, description = "Authentication required or invalid bearer key", body = crate::http::errors::ProblemDetails),
        (status = 403, description = "Insufficient permissions or missing CSRF token", body = crate::http::errors::ProblemDetails),
        (status = 404, description = "Upload folder not found", body = crate::http::errors::ProblemDetails),
        (status = 409, description = "Quota or idempotency conflict", body = crate::http::errors::ProblemDetails),
        (status = 413, description = "Upload exceeds the configured limit", body = crate::http::errors::ProblemDetails),
        (status = 415, description = "Unsupported media type", body = crate::http::errors::ProblemDetails),
        (status = 422, description = "Invalid upload or image", body = crate::http::errors::ProblemDetails),
        (status = 500, description = "Internal error", body = crate::http::errors::ProblemDetails)
    ),
    security(("sessionCookie" = []),("bearerAuth" = []))
)]
#[post("/uploads")]
pub(crate) async fn create_upload(
    req: HttpRequest,
    services: web::Data<PasteService>,
    query: web::Query<RawUpload>,
    mut payload: web::Payload,
) -> HttpResponse {
    use actix_web::HttpMessage;
    let p = attempt!(principal(&services, &req)
        .await
        .and_then(|v| require_mutation(&services, &req, v)));
    let owner = attempt!(domain::account(&p, "upload:write").map_err(domain_error));
    let key = attempt!(pastes::idempotency_key(&req));
    let policy = attempt!(domain::hosting(&services.storage, owner)
        .await
        .map_err(domain_error));
    let (form, file) = match req.content_type() {
        "multipart/form-data" => attempt!(multipart(&req, &services, payload, &policy).await),
        "application/octet-stream" => {
            let form = query.into_inner();
            let limit = attempt!(policy
                .limit(form.kind.as_deref().unwrap_or_default())
                .map_err(domain_error));
            let mut staged =
                attempt!(stage(&services, form.filename.as_deref().unwrap_or_default()).await);
            attempt!(stream_upload(&mut payload, &mut staged, limit).await);
            (form, staged)
        }
        _ => {
            return error(
                StatusCode::UNSUPPORTED_MEDIA_TYPE,
                "unsupported_upload",
                "Use multipart/form-data or application/octet-stream",
            )
        }
    };
    let meta = Metadata {
        folder_id: attempt!(form
            .folder_id
            .as_deref()
            .map(str::parse::<i64>)
            .transpose()
            .map_err(invalid)),
        title: form.title.unwrap_or_default(),
        visibility: form.visibility.unwrap_or_else(|| "unlisted".into()),
        expires_at: attempt!(form
            .expires_at
            .as_deref()
            .map(contract::parse_timestamp)
            .transpose()
            .map_err(invalid)),
    };
    let (row, replay) = attempt!(domain::create(
        &services.storage,
        &p,
        form.kind.as_deref().unwrap_or_default(),
        meta,
        file,
        key
    )
    .await
    .map_err(domain_error));
    let data = resource(&req, &p, row);
    let mut response = HttpResponse::Created();
    response
        .insert_header((header::LOCATION, data.url.clone()))
        .insert_header((header::ETAG, data.etag.clone()))
        .insert_header(("Idempotency-Replayed", replay.to_string()));
    if pastes::accepts(&req, "text/plain") {
        response
            .content_type("text/plain; charset=utf-8")
            .body(data.direct_url)
    } else {
        response.json(data)
    }
}
