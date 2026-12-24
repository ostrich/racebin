use super::folders::FolderInput;
use super::*;
use crate::folders::{Folder, FolderOverview};
use utoipa::ToSchema;

#[derive(Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
struct MoveUploadsInput {
    #[schema(value_type = std::collections::HashSet<String>, min_items = 1, max_items = 100)]
    ids: Vec<String>,
    #[schema(minimum = 1)]
    folder_id: Option<i64>,
}

#[derive(Serialize, ToSchema)]
pub(crate) struct UploadFolderResource {
    #[schema(minimum = 1)]
    pub id: i64,
    pub name: String,
    #[schema(format = DateTime)]
    pub created_at: String,
    #[schema(minimum = 0)]
    pub upload_count: i64,
}

impl From<Folder> for UploadFolderResource {
    fn from(folder: Folder) -> Self {
        Self {
            id: folder.id,
            name: folder.name,
            created_at: contract::format_timestamp(folder.created_at),
            upload_count: folder.item_count,
        }
    }
}

#[derive(Serialize, ToSchema)]
pub(crate) struct UploadFolderOverviewResource {
    pub items: Vec<UploadFolderResource>,
    #[schema(minimum = 0)]
    pub total_count: i64,
    #[schema(minimum = 0)]
    pub unfiled_count: i64,
}

impl From<FolderOverview> for UploadFolderOverviewResource {
    fn from(overview: FolderOverview) -> Self {
        Self {
            items: overview.items.into_iter().map(Into::into).collect(),
            total_count: overview.total_count,
            unfiled_count: overview.unfiled_count,
        }
    }
}

#[derive(Serialize, ToSchema)]
struct UploadRevision {
    id: String,
    etag: String,
}

#[derive(Serialize, ToSchema)]
struct UploadRevisionResponse {
    uploads: Vec<UploadRevision>,
}

pub(super) fn configure(config: &mut web::ServiceConfig) {
    config
        .service(list_upload_folders)
        .service(create_upload_folder)
        .service(rename_upload_folder)
        .service(delete_upload_folder)
        .service(move_uploads);
}

#[utoipa::path(
    get, path = "/upload-folders", tag = "uploads",
    responses(
        (status = 200, description = "The authenticated user's folders and counts", body = UploadFolderOverviewResource),
        (status = 401, description = "Authentication required", body = crate::http::errors::ProblemDetails),
        (status = 403, description = "API key lacks upload:list", body = crate::http::errors::ProblemDetails),
        (status = 500, description = "Internal error", body = crate::http::errors::ProblemDetails)
    ),
    security(("bearerAuth" = []), ("sessionCookie" = []))
)]
#[get("/upload-folders")]
pub(crate) async fn list_upload_folders(
    req: HttpRequest,
    services: web::Data<PasteService>,
) -> HttpResponse {
    let value = match principal(&services, &req).await.and_then(require_auth) {
        Ok(value) => value,
        Err(response) => return response,
    };
    match services.storage.upload_folders().list(&value).await {
        Ok(folders) => HttpResponse::Ok().json(UploadFolderOverviewResource::from(folders)),
        Err(value) => domain_error(value),
    }
}

#[utoipa::path(
    post, path = "/upload-folders", tag = "uploads",
    params(("X-CSRF-Token" = Option<String>, Header, description = "Required for session-cookie mutations")),
    request_body = FolderInput,
    responses(
        (status = 201, description = "Folder created", body = UploadFolderResource),
        (status = 400, description = "Invalid folder name", body = crate::http::errors::ProblemDetails),
        (status = 401, description = "Authentication required", body = crate::http::errors::ProblemDetails),
        (status = 403, description = "API key lacks upload:write or CSRF failed", body = crate::http::errors::ProblemDetails),
        (status = 409, description = "Folder name already exists", body = crate::http::errors::ProblemDetails),
        (status = 500, description = "Internal error", body = crate::http::errors::ProblemDetails)
    ),
    security(("bearerAuth" = []), ("sessionCookie" = []))
)]
#[post("/upload-folders")]
pub(crate) async fn create_upload_folder(
    req: HttpRequest,
    services: web::Data<PasteService>,
    body: web::Json<FolderInput>,
) -> HttpResponse {
    let value = match principal(&services, &req)
        .await
        .and_then(|value| require_mutation(&services, &req, value))
    {
        Ok(value) => value,
        Err(response) => return response,
    };
    match services
        .storage
        .upload_folders()
        .create(&value, &body.name)
        .await
    {
        Ok(folder) => HttpResponse::Created().json(UploadFolderResource::from(folder)),
        Err(value) => domain_error(value),
    }
}

#[utoipa::path(
    patch, path = "/upload-folders/{folder_id}", tag = "uploads",
    params(("folder_id" = i64, Path, description = "Folder ID"),
        ("X-CSRF-Token" = Option<String>, Header, description = "Required for session-cookie mutations")),
    request_body = FolderInput,
    responses(
        (status = 200, description = "Folder renamed", body = UploadFolderResource),
        (status = 400, description = "Invalid folder name", body = crate::http::errors::ProblemDetails),
        (status = 401, description = "Authentication required", body = crate::http::errors::ProblemDetails),
        (status = 403, description = "Insufficient permission or CSRF failure", body = crate::http::errors::ProblemDetails),
        (status = 404, description = "Folder not found", body = crate::http::errors::ProblemDetails),
        (status = 409, description = "Folder name already exists", body = crate::http::errors::ProblemDetails),
        (status = 500, description = "Internal error", body = crate::http::errors::ProblemDetails)
    ),
    security(("bearerAuth" = []), ("sessionCookie" = []))
)]
#[patch("/upload-folders/{folder_id}")]
pub(crate) async fn rename_upload_folder(
    req: HttpRequest,
    services: web::Data<PasteService>,
    folder_id: web::Path<i64>,
    body: web::Json<FolderInput>,
) -> HttpResponse {
    let value = match principal(&services, &req)
        .await
        .and_then(|value| require_mutation(&services, &req, value))
    {
        Ok(value) => value,
        Err(response) => return response,
    };
    match services
        .storage
        .upload_folders()
        .rename(&value, *folder_id, &body.name)
        .await
    {
        Ok(Some(folder)) => HttpResponse::Ok().json(UploadFolderResource::from(folder)),
        Ok(None) => error(StatusCode::NOT_FOUND, "not_found", "Folder not found"),
        Err(value) => domain_error(value),
    }
}

#[utoipa::path(
    delete, path = "/upload-folders/{folder_id}", tag = "uploads",
    params(("folder_id" = i64, Path, description = "Folder ID"),
        ("X-CSRF-Token" = Option<String>, Header, description = "Required for session-cookie mutations")),
    responses(
        (status = 200, description = "Folder deleted; its uploads become unfiled with replacement entity tags", body = UploadRevisionResponse),
        (status = 401, description = "Authentication required", body = crate::http::errors::ProblemDetails),
        (status = 403, description = "Insufficient permission or CSRF failure", body = crate::http::errors::ProblemDetails),
        (status = 404, description = "Folder not found", body = crate::http::errors::ProblemDetails),
        (status = 500, description = "Internal error", body = crate::http::errors::ProblemDetails)
    ),
    security(("bearerAuth" = []), ("sessionCookie" = []))
)]
#[delete("/upload-folders/{folder_id}")]
pub(crate) async fn delete_upload_folder(
    req: HttpRequest,
    services: web::Data<PasteService>,
    folder_id: web::Path<i64>,
) -> HttpResponse {
    let value = match principal(&services, &req)
        .await
        .and_then(|value| require_mutation(&services, &req, value))
    {
        Ok(value) => value,
        Err(response) => return response,
    };
    match services
        .storage
        .upload_folders()
        .delete(&value, *folder_id)
        .await
    {
        Ok(Some(revisions)) => HttpResponse::Ok().json(revision_response(revisions)),
        Ok(None) => error(StatusCode::NOT_FOUND, "not_found", "Folder not found"),
        Err(value) => domain_error(value),
    }
}

#[utoipa::path(
    patch, path = "/uploads", tag = "uploads",
    params(("X-CSRF-Token" = Option<String>, Header, description = "Required for session-cookie mutations")),
    request_body = MoveUploadsInput,
    responses(
        (status = 200, description = "Uploads moved with replacement entity tags", body = UploadRevisionResponse),
        (status = 400, description = "Invalid upload or folder selection", body = crate::http::errors::ProblemDetails),
        (status = 401, description = "Authentication required", body = crate::http::errors::ProblemDetails),
        (status = 403, description = "Insufficient permission or CSRF failure", body = crate::http::errors::ProblemDetails),
        (status = 404, description = "Upload or folder not found", body = crate::http::errors::ProblemDetails),
        (status = 500, description = "Internal error", body = crate::http::errors::ProblemDetails)
    ),
    security(("bearerAuth" = []), ("sessionCookie" = []))
)]
#[patch("/uploads")]
pub(crate) async fn move_uploads(
    req: HttpRequest,
    services: web::Data<PasteService>,
    body: web::Json<MoveUploadsInput>,
) -> HttpResponse {
    let value = match principal(&services, &req)
        .await
        .and_then(|value| require_mutation(&services, &req, value))
    {
        Ok(value) => value,
        Err(response) => return response,
    };
    match services
        .storage
        .upload_folders()
        .move_items(&value, &body.ids, body.folder_id)
        .await
    {
        Ok(revisions) => HttpResponse::Ok().json(revision_response(revisions)),
        Err(value) => domain_error(value),
    }
}

fn revision_response(revisions: Vec<(String, i64)>) -> UploadRevisionResponse {
    UploadRevisionResponse {
        uploads: revisions
            .into_iter()
            .map(|(id, revision)| UploadRevision {
                etag: crate::uploads::etag(&id, revision),
                id,
            })
            .collect(),
    }
}
