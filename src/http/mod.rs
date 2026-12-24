// HTTP helpers deliberately return ready-to-send responses for early rejection.
// Actix's response type exceeds Clippy's size threshold; boxing every rejection
// would add allocations solely to accommodate that upstream representation.
#![allow(clippy::result_large_err)]

use crate::accounts::{self as accounts, api_keys};
use crate::args::ARGS;
use crate::pastes::{PasteInput, PasteQuery, PasteService, Principal};
use actix_files::NamedFile;
use actix_multipart::Multipart;
use actix_web::cookie::{Cookie, SameSite};
use actix_web::dev::Service;
use actix_web::http::{header, StatusCode};
use actix_web::{delete, get, patch, post, put, web, HttpRequest, HttpResponse, Responder};
use auth::{principal, require_admin, require_auth, require_mutation};
use errors::{domain_error, error, internal};
use futures::{StreamExt, TryStreamExt};
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::{Path, PathBuf};
use tokio::io::AsyncWriteExt;
use zip::write::SimpleFileOptions;

use crate::instance::audit::{Action, Actor, Event};
fn audit_actor(req: &HttpRequest, p: &Principal) -> Actor {
    Actor::authenticated(p, auth::client_address(req))
}
mod account;
mod admin;
mod api_key_routes;
mod assets;
pub(crate) mod attachments;
mod auth;
mod contract;
mod cookies;
mod errors;
mod folders;
pub(crate) mod openapi;
mod pastes;
mod upload_folders;
mod uploads;

#[derive(Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
struct EnabledInput {
    enabled: bool,
}

pub fn configure(config: &mut web::ServiceConfig) {
    config
        .app_data(
            web::JsonConfig::default()
                .limit(crate::limits::MAX_CONTENT_SIZE_BYTES)
                .error_handler(|parse_error, _| {
                    actix_web::error::InternalError::from_response(
                        parse_error,
                        error(
                            StatusCode::BAD_REQUEST,
                            "invalid_json",
                            "Request body is not valid for this endpoint",
                        ),
                    )
                    .into()
                }),
        )
        .app_data(web::QueryConfig::default().error_handler(|parse_error, _| {
            actix_web::error::InternalError::from_response(
                parse_error,
                error(
                    StatusCode::BAD_REQUEST,
                    "invalid_query",
                    "Query parameters are not valid for this endpoint",
                ),
            )
            .into()
        }))
        .service(web::resource("/healthz").route(web::get().to(openapi::health)))
        .service(web::resource("/readyz").route(web::get().to(openapi::ready)))
        .service(
            web::scope("/api/v1")
                .wrap_fn(|request, service| {
                    let response = service.call(request);
                    async move {
                        let mut response = response.await?;
                        response.headers_mut().insert(
                            header::CACHE_CONTROL,
                            header::HeaderValue::from_static("private, no-store"),
                        );
                        Ok(response)
                    }
                })
                .configure(openapi::configure)
                .configure(account::configure)
                .configure(folders::configure)
                .configure(upload_folders::configure)
                .configure(uploads::configure)
                .configure(pastes::configure)
                .configure(attachments::configure)
                .configure(api_key_routes::configure)
                .configure(admin::configure),
        )
        .configure(uploads::delivery::routes)
        .service(web::resource("/assets/{path:.*}").route(web::get().to(assets::asset)))
        .default_service(web::route().to(assets::spa));
}

async fn stream_upload<E: std::fmt::Display>(
    input: &mut (impl futures::Stream<Item = Result<web::Bytes, E>> + Unpin),
    staged: &mut crate::upload_storage::StagedUpload,
    limit: usize,
) -> Result<(), HttpResponse> {
    use sha2::{Digest, Sha256};
    let mut output = tokio::fs::File::create(staged.path())
        .await
        .map_err(|e| internal(e.to_string()))?;
    let mut digest = Sha256::new();
    let mut size = 0usize;
    while let Some(chunk) = input.next().await {
        let chunk =
            chunk.map_err(|e| error(StatusCode::BAD_REQUEST, "invalid_upload", e.to_string()))?;
        size = size.saturating_add(chunk.len());
        if size > limit {
            return Err(error(
                StatusCode::PAYLOAD_TOO_LARGE,
                "attachment_too_large",
                "Upload exceeds configured size limit",
            ));
        }
        digest.update(&chunk);
        output
            .write_all(&chunk)
            .await
            .map_err(|e| internal(e.to_string()))?;
    }
    // Tokio writes may still be in flight until flush completes.
    output.flush().await.map_err(|e| internal(e.to_string()))?;
    staged.size_bytes = size as i64;
    staged.digest = crate::crypto::lower_hex(&digest.finalize());
    Ok(())
}
