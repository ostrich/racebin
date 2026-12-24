use super::*;
use crate::upload_storage::StagedUpload;
use crate::uploads::{self as domain, Metadata, Upload};
macro_rules! attempt {
    ($result:expr) => {
        match $result {
            Ok(v) => v,
            Err(r) => return r,
        }
    };
}
mod creation;
pub(super) mod delivery;
pub(crate) use creation::*;

pub(super) fn configure(c: &mut web::ServiceConfig) {
    c.service(create_upload)
        .service(list_uploads)
        .service(get_upload)
        .service(update_upload)
        .service(delete_upload)
        .service(admin_uploads);
}

fn image_filename(upload: &Upload) -> String {
    format!("{}.{}", upload.id, extension(upload))
}

fn extension(upload: &Upload) -> &'static str {
    match upload.media_type.as_str() {
        "image/jpeg" => "jpg",
        "image/gif" => "gif",
        "image/webp" => "webp",
        "image/png" => "png",
        _ => "bin",
    }
}

#[derive(Serialize, utoipa::ToSchema)]
pub(crate) struct UploadResource {
    id: String,
    owner_id: i64,
    /// Private to the owner's library. Missing when unfiled or not authorized.
    #[serde(skip_serializing_if = "Option::is_none")]
    folder_id: Option<i64>,
    owner_username: Option<String>,
    kind: String,
    /// For images, only the owner's session or read-authorized key sees the original
    /// name. Other callers receive the upload ID plus the detected extension.
    /// Use download_url directly; do not construct it from this field.
    filename: String,
    title: String,
    visibility: String,
    media_type: String,
    size_bytes: i64,
    width: Option<i64>,
    height: Option<i64>,
    #[schema(format=DateTime)]
    created_at: String,
    #[schema(format=DateTime)]
    updated_at: String,
    #[schema(format=DateTime)]
    expires_at: Option<String>,
    url: String,
    direct_url: String,
    download_url: String,
    thumbnail_url: Option<String>,
    etag: String,
    can_edit: bool,
    can_delete: bool,
}
fn resource(req: &HttpRequest, p: &Principal, u: Upload) -> UploadResource {
    let id = &u.id;
    let url = contract::absolute(req, &format!("/uploads/{id}"));
    let (public_name, direct_url, download_url, thumbnail_url) = if u.kind == "image" {
        let public_name = image_filename(&u);
        let owner_can_read = p.user_id() == Some(u.owner_id) && u.can(p, "upload:read");
        let direct = contract::absolute(req, &format!("/i/{public_name}"));
        let download = contract::absolute(req, &format!("/f/{public_name}"));
        (
            (!owner_can_read).then_some(public_name),
            direct,
            download,
            Some(contract::absolute(req, &format!("/t/{id}.png"))),
        )
    } else {
        let mut segment = url::Url::parse("https://placeholder.invalid/").expect("static URL");
        segment
            .path_segments_mut()
            .expect("hierarchical")
            .push(&u.filename);
        let download = contract::absolute(req, &format!("/f/{id}{}", segment.path()));
        (None, download.clone(), download, None)
    };
    let folder_id = u.folder_id.filter(|_| {
        p.user_id() == Some(u.owner_id)
            && (matches!(p, Principal::Session(_)) || p.can("upload:list") || p.can("upload:write"))
    });
    UploadResource {
        folder_id,
        url,
        direct_url,
        download_url,
        thumbnail_url,
        etag: u.etag(),
        can_edit: u.can(p, "upload:write"),
        can_delete: u.can(p, "upload:delete"),
        id: u.id,
        owner_id: u.owner_id,
        owner_username: u.owner_username.filter(|_| p.can("upload:manage")),
        kind: u.kind,
        filename: public_name.unwrap_or(u.filename),
        title: u.title,
        visibility: u.visibility,
        media_type: u.media_type,
        size_bytes: u.size_bytes,
        width: u.width,
        height: u.height,
        created_at: contract::format_timestamp(u.created_at),
        updated_at: contract::format_timestamp(u.updated_at),
        expires_at: u.expires_at.map(contract::format_timestamp),
    }
}

#[derive(Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in=Query)]
#[serde(deny_unknown_fields)]
pub(crate) struct UploadQuery {
    q: Option<String>,
    /// Owner library only. Cannot be combined with unfiled=true.
    #[param(minimum = 1)]
    folder_id: Option<i64>,
    /// Owner library only.
    unfiled: Option<bool>,
    kind: Option<String>,
    visibility: Option<String>,
    expiration: Option<String>,
    /// Only accepted for administrative listings.
    owner_id: Option<i64>,
    min_size_bytes: Option<i64>,
    max_size_bytes: Option<i64>,
    #[param(format=DateTime)]
    created_after: Option<String>,
    #[param(format=DateTime)]
    created_before: Option<String>,
    /// newest, oldest, largest, smallest or name.
    sort: Option<String>,
    page: Option<u32>,
    page_size: Option<u32>,
}
#[derive(Serialize, utoipa::ToSchema)]
pub(crate) struct UploadPage {
    items: Vec<UploadResource>,
    pagination: contract::Pagination,
}

fn invalid(msg: impl std::fmt::Display) -> HttpResponse {
    error(StatusCode::BAD_REQUEST, "invalid_upload", msg.to_string())
}
async fn listing(
    req: HttpRequest,
    services: web::Data<PasteService>,
    q: UploadQuery,
    admin: bool,
) -> HttpResponse {
    let p = attempt!(principal(&services, &req).await.and_then(require_auth));
    let (page, page_size) =
        attempt!(
            contract::page_parameters(q.page, q.page_size, crate::limits::DEFAULT_PAGE_SIZE)
                .map_err(invalid)
        );
    let filter = domain::Filter {
        page,
        page_size,
        owner: q.owner_id,
        folder_id: q.folder_id,
        unfiled: q.unfiled.unwrap_or_default(),
        search: q.q.unwrap_or_default(),
        sort: q.sort,
        kind: q.kind,
        visibility: q.visibility,
        expiration: q.expiration,
        min_bytes: q.min_size_bytes,
        max_bytes: q.max_size_bytes,
        after: attempt!(q
            .created_after
            .as_deref()
            .map(contract::parse_timestamp)
            .transpose()
            .map_err(invalid)),
        before: attempt!(q
            .created_before
            .as_deref()
            .map(contract::parse_timestamp)
            .transpose()
            .map_err(invalid)),
    };
    let result = attempt!(domain::list(&services.storage, &p, admin, filter)
        .await
        .map_err(domain_error));
    HttpResponse::Ok().json(UploadPage {
        items: result
            .items
            .into_iter()
            .map(|mut u| {
                if admin {
                    u.folder_id = None;
                }
                resource(&req, &p, u)
            })
            .collect(),
        pagination: contract::Pagination {
            page,
            page_size,
            total_items: result.total_items,
            total_pages: contract::total_pages(result.total_items, page_size),
        },
    })
}
#[utoipa::path(
    get,
    path = "/uploads",
    tag = "uploads",
    description = "List owned uploads",
    params(UploadQuery),
    responses(
        (status = 200, description = "Success", body = UploadPage),
        (status = 400, description = "Invalid request", body = crate::http::errors::ProblemDetails),
        (status = 401, description = "Authentication required or invalid bearer key", body = crate::http::errors::ProblemDetails),
        (status = 403, description = "Insufficient permissions or missing CSRF token", body = crate::http::errors::ProblemDetails),
        (status = 404, description = "Not found or unavailable", body = crate::http::errors::ProblemDetails),
        (status = 500, description = "Internal error", body = crate::http::errors::ProblemDetails)
    ),
    security(("sessionCookie" = []),("bearerAuth" = []))
)]
#[get("/uploads")]
pub(crate) async fn list_uploads(
    req: HttpRequest,
    services: web::Data<PasteService>,
    query: web::Query<UploadQuery>,
) -> HttpResponse {
    listing(req, services, query.into_inner(), false).await
}
#[utoipa::path(
    get,
    path = "/admin/uploads",
    tag = "uploads",
    description = "List all uploaded files and images",
    params(UploadQuery),
    responses(
        (status = 200, description = "Success", body = UploadPage),
        (status = 400, description = "Invalid request", body = crate::http::errors::ProblemDetails),
        (status = 401, description = "Authentication required or invalid bearer key", body = crate::http::errors::ProblemDetails),
        (status = 403, description = "Insufficient permissions or missing CSRF token", body = crate::http::errors::ProblemDetails),
        (status = 404, description = "Not found or unavailable", body = crate::http::errors::ProblemDetails),
        (status = 500, description = "Internal error", body = crate::http::errors::ProblemDetails)
    ),
    security(("sessionCookie" = []),("bearerAuth" = []))
)]
#[get("/admin/uploads")]
pub(crate) async fn admin_uploads(
    req: HttpRequest,
    services: web::Data<PasteService>,
    query: web::Query<UploadQuery>,
) -> HttpResponse {
    listing(req, services, query.into_inner(), true).await
}

#[utoipa::path(
    get,
    path = "/uploads/{id}",
    tag = "uploads",
    description = "Unlisted uploads are available by link. Private uploads require ownership or upload:manage.",
    params(("id" = String,Path)),
    responses(
        (status = 200, description = "Success", body = UploadResource, headers(("ETag" = String))),
        (status = 401, description = "Authentication required or invalid bearer key", body = crate::http::errors::ProblemDetails),
        (status = 404, description = "Not found or unavailable", body = crate::http::errors::ProblemDetails),
        (status = 500, description = "Internal error", body = crate::http::errors::ProblemDetails)
    ),
    security((),("sessionCookie" = []),("bearerAuth" = []))
)]
#[get("/uploads/{id}")]
pub(crate) async fn get_upload(
    req: HttpRequest,
    services: web::Data<PasteService>,
    id: web::Path<String>,
) -> HttpResponse {
    let p = attempt!(principal(&services, &req).await);
    let row = attempt!(domain::read(&services.storage, &p, &id)
        .await
        .map_err(domain_error));
    HttpResponse::Ok()
        .insert_header((header::ETAG, row.etag()))
        .json(resource(&req, &p, row))
}

#[derive(Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
struct UploadUpdate {
    /// Omit to retain the folder; null moves to Uncategorized.
    #[serde(default, deserialize_with = "contract::optional_nullable")]
    #[schema(minimum = 1)]
    folder_id: Option<Option<i64>>,
    #[serde(default, deserialize_with = "contract::optional_non_null")]
    title: Option<String>,
    #[serde(default, deserialize_with = "contract::optional_non_null")]
    visibility: Option<String>,
    /// Omit to retain expiration; null removes it.
    #[serde(default, deserialize_with = "contract::optional_nullable")]
    #[schema(format=DateTime)]
    expires_at: Option<Option<String>>,
}

async fn mutation(
    req: &HttpRequest,
    services: &PasteService,
    id: &str,
    scope: &str,
) -> Result<(Principal, Upload), HttpResponse> {
    let p = require_mutation(services, req, principal(services, req).await?)?;
    let row = domain::find(&services.storage, id)
        .await
        .map_err(domain_error)?;
    if !row.can(&p, scope) {
        return Err(domain_error(domain::missing()));
    }
    let condition = req.headers().get(header::IF_MATCH).ok_or_else(|| {
        error(
            StatusCode::PRECONDITION_REQUIRED,
            "precondition_required",
            "If-Match required",
        )
    })?;
    if !condition
        .to_str()
        .unwrap_or("")
        .split(',')
        .any(|v| v.trim() == "*" || v.trim() == row.etag())
    {
        return Err(domain_error(
            crate::domain_error::DomainError::precondition("Upload changed"),
        ));
    }
    Ok((p, row))
}
#[utoipa::path(
    patch,
    path = "/uploads/{id}",
    tag = "uploads",
    description = "Edit folder, title, expiration or visibility without changing file bytes.",
    params(("id" = String,Path),("If-Match" = String,Header),("X-CSRF-Token" = Option<String>,Header)),
    request_body = UploadUpdate,
    responses(
        (status = 200, description = "Success", body = UploadResource, headers(("ETag" = String))),
        (status = 400, description = "Invalid request", body = crate::http::errors::ProblemDetails),
        (status = 401, description = "Authentication required or invalid bearer key", body = crate::http::errors::ProblemDetails),
        (status = 403, description = "Insufficient permissions or missing CSRF token", body = crate::http::errors::ProblemDetails),
        (status = 404, description = "Not found or unavailable", body = crate::http::errors::ProblemDetails),
        (status = 412, description = "Revision changed", body = crate::http::errors::ProblemDetails),
        (status = 428, description = "If-Match required", body = crate::http::errors::ProblemDetails),
        (status = 500, description = "Internal error", body = crate::http::errors::ProblemDetails)
    ),
    security(("sessionCookie" = []),("bearerAuth" = []))
)]
#[patch("/uploads/{id}")]
pub(crate) async fn update_upload(
    req: HttpRequest,
    services: web::Data<PasteService>,
    id: web::Path<String>,
    body: web::Json<UploadUpdate>,
) -> HttpResponse {
    let (p, row) = attempt!(mutation(&req, &services, &id, "upload:write").await);
    let b = body.into_inner();
    if b.folder_id.is_none()
        && b.title.is_none()
        && b.visibility.is_none()
        && b.expires_at.is_none()
    {
        return invalid("Empty update");
    }
    if b.folder_id.is_some() && domain::account(&p, "upload:write").ok() != Some(row.owner_id) {
        return error(
            StatusCode::FORBIDDEN,
            "forbidden",
            "Only the owner can organize uploads",
        );
    }
    let meta = Metadata {
        folder_id: b.folder_id.unwrap_or(row.folder_id),
        title: b.title.unwrap_or_else(|| row.title.clone()),
        visibility: b.visibility.unwrap_or_else(|| row.visibility.clone()),
        expires_at: match b.expires_at {
            None => row.expires_at,
            Some(t) => attempt!(t
                .as_deref()
                .map(contract::parse_timestamp)
                .transpose()
                .map_err(invalid)),
        },
    };
    let updated = attempt!(domain::update(&services.storage, &p, &row, meta)
        .await
        .map_err(domain_error));
    HttpResponse::Ok()
        .insert_header((header::ETAG, updated.etag()))
        .json(resource(&req, &p, updated))
}
#[utoipa::path(
    delete,
    path = "/uploads/{id}",
    tag = "uploads",
    description = "Delete the upload and invalidate its links.",
    params(("id" = String,Path),("If-Match" = String,Header),("X-CSRF-Token" = Option<String>,Header)),
    responses(
        (status = 204, description = "Success"),
        (status = 401, description = "Authentication required or invalid bearer key", body = crate::http::errors::ProblemDetails),
        (status = 403, description = "Insufficient permissions or missing CSRF token", body = crate::http::errors::ProblemDetails),
        (status = 404, description = "Not found or unavailable", body = crate::http::errors::ProblemDetails),
        (status = 412, description = "Revision changed", body = crate::http::errors::ProblemDetails),
        (status = 428, description = "If-Match required", body = crate::http::errors::ProblemDetails),
        (status = 500, description = "Internal error", body = crate::http::errors::ProblemDetails)
    ),
    security(("sessionCookie" = []),("bearerAuth" = []))
)]
#[delete("/uploads/{id}")]
pub(crate) async fn delete_upload(
    req: HttpRequest,
    services: web::Data<PasteService>,
    id: web::Path<String>,
) -> HttpResponse {
    let (p, row) = attempt!(mutation(&req, &services, &id, "upload:delete").await);
    attempt!(domain::delete(&services.storage, &p, &row)
        .await
        .map_err(domain_error));
    if p.user_id() != Some(row.owner_id) {
        Event::new(Action::DeleteUpload)
            .target(row.id, Some(row.filename))
            .affected(Some(row.owner_id))
            .record(&services.storage, &audit_actor(&req, &p))
            .await;
    }
    HttpResponse::NoContent().finish()
}
