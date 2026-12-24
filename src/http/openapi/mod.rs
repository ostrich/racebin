use super::*;
use utoipa::{Modify, OpenApi};

#[derive(OpenApi)]
#[openapi(
    paths(
crate::http::uploads::create_upload,
crate::http::uploads::get_upload,
crate::http::uploads::update_upload,
crate::http::uploads::delete_upload,
crate::http::uploads::list_uploads,
crate::http::uploads::admin_uploads,
        crate::http::pastes::list_pastes,
        crate::http::pastes::create_paste,
        crate::http::pastes::get_paste,
        crate::http::pastes::get_paste_raw,
        crate::http::pastes::get_paste_source,
        crate::http::pastes::read_paste,
        crate::http::pastes::update_paste,
        crate::http::pastes::delete_paste,
        crate::http::pastes::convert_paste_content,
        crate::http::attachments::upload_attachments,
        crate::http::attachments::get_attachment,
        crate::http::attachments::delete_attachment,
        crate::http::attachments::get_archive,
        crate::http::attachments::get_qr,
        crate::http::upload_folders::list_upload_folders,
        crate::http::upload_folders::create_upload_folder,
        crate::http::upload_folders::rename_upload_folder,
        crate::http::upload_folders::delete_upload_folder,
        crate::http::upload_folders::move_uploads,
        crate::http::folders::list_folders,
        crate::http::folders::create_folder,
        crate::http::folders::rename_folder,
        crate::http::folders::delete_folder,
        crate::http::folders::move_pastes,
        crate::http::account::get_session,
        crate::http::account::login,
        crate::http::account::logout,
        crate::http::account::reauthenticate,
        crate::http::account::change_password,
        crate::http::account::reset_password,
        crate::http::account::redeem_invitation,
        crate::http::api_key_routes::list_keys,
        crate::http::api_key_routes::create_key,
        crate::http::api_key_routes::update_key,
        crate::http::api_key_routes::delete_key,
        crate::http::admin::admin_set_hosting,
        crate::http::admin::admin_sessions,crate::http::admin::admin_revoke_session,crate::http::admin::admin_bulk_users,
        crate::http::admin::admin_users,
        crate::http::admin::admin_summary,
        crate::http::admin::admin_user,
        crate::http::admin::admin_pastes,
        crate::http::admin::admin_update_user,
        crate::http::admin::admin_update_user_role,
        crate::http::admin::admin_transfer_ownership,
        crate::http::admin::admin_settings,
        crate::http::admin::admin_replace_settings,
        crate::http::admin::admin_audit_events,
        crate::http::admin::admin_create_password_reset,
        crate::http::admin::admin_revoke_user_sessions,
        crate::http::admin::admin_revoke_user_keys,
        crate::http::admin::admin_invitations,
        crate::http::admin::admin_create_invitation,
        crate::http::admin::admin_update_invitation,
        crate::http::admin::admin_revoke_invitation,
        crate::http::admin::admin_keys,
        crate::http::admin::admin_update_key,
        crate::http::admin::admin_delete_key,
        discovery::api_root,
        discovery::get_openapi,
        discovery::get_capabilities,
        discovery::get_languages,
        discovery::get_health,
        discovery::get_readiness
    ),
    components(schemas(
        crate::http::contract::BodyInput,
        crate::http::contract::BodyOutput,
        crate::http::contract::CreatePasteRequest,
        crate::http::contract::UpdatePasteRequest,
        crate::http::contract::PasteMetadataResource,
        crate::http::contract::PasteResource,
        crate::http::contract::PasteSummary,
        crate::http::contract::PastePage,
        crate::http::contract::Pagination,
        crate::http::contract::AttachmentResource,
        crate::http::pastes::OwnerFilter,
        crate::http::pastes::ExpirationFilter,
        crate::http::pastes::ReadLimitFilter,
        crate::http::pastes::PasteSort,
        crate::http::pastes::SortDirection,
        crate::http::errors::ProblemDetails
    )),
    modifiers(&Security),
    tags(
        (name = "pastes"),
        (name = "attachments"),
        (name = "folders"),
        (name = "account"),
        (name = "api keys"),
        (name = "administration"),
        (name = "discovery")
    )
)]
struct ApiDoc;

pub(crate) fn openapi_document() -> utoipa::openapi::OpenApi {
    ApiDoc::openapi()
}

struct Security;

impl Modify for Security {
    fn modify(&self, openapi: &mut utoipa::openapi::OpenApi) {
        use utoipa::openapi::security::{
            ApiKey, ApiKeyValue, Http, HttpAuthScheme, SecurityScheme,
        };
        let components = openapi.components.get_or_insert_with(Default::default);
        components.add_security_scheme(
            "bearerAuth",
            SecurityScheme::Http(Http::new(HttpAuthScheme::Bearer)),
        );
        components.add_security_scheme(
            "sessionCookie",
            SecurityScheme::ApiKey(ApiKey::Cookie(ApiKeyValue::new("racebin_session"))),
        );
        openapi.info.title = "Racebin API".into();
        openapi.info.version = env!("CARGO_PKG_VERSION").into();
        openapi.servers = Some(vec![utoipa::openapi::Server::new("/api/v1")]);
        responses::normalize_problem_media_types(openapi);
        parameters::normalize_optional_header_schemas(openapi);
        schemas::refine_component_schemas(openapi);
        parameters::refine_parameter_schemas(openapi);
        parameters::constrain_numeric_path_ids(openapi);
        scopes::add_scope_extensions(openapi);
    }
}

mod parameters;
mod responses;
mod schemas;
mod scopes;
#[cfg(test)]
use scopes::operation_scopes;
mod discovery;
#[cfg(test)]
use discovery::canonical_base_urls;
pub(crate) use discovery::{configure, health, ready};

#[cfg(test)]
mod tests;
