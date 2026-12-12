use super::*;
#[derive(Serialize, utoipa::ToSchema)]
struct SessionRow {
    id: i64,
    /// True for the session making this request.
    current: bool,
    /// Address at login, not the most recent request.
    login_ip: Option<String>,
    /// Browser and OS family hint, not a verified device identity.
    client_label: Option<String>,
    #[schema(format=DateTime)]
    created_at: String,
    #[schema(format=DateTime)]
    last_used_at: String,
    #[schema(format=DateTime)]
    expires_at: String,
}
#[derive(Serialize, utoipa::ToSchema)]
struct AdminSessionPage {
    items: Vec<SessionRow>,
    pagination: contract::Pagination,
}
#[derive(Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in=Query)]
pub(crate) struct SessionQuery {
    /// One-based result page.
    #[param(minimum = 1)]
    page: Option<u32>,
    /// Maximum sessions per page. Defaults to 25.
    #[param(minimum = 1, maximum = 100)]
    page_size: Option<u32>,
}

fn browser_admin(value: Principal) -> Result<Principal, HttpResponse> {
    require_admin(&value, "user:manage")?;
    if !matches!(value, Principal::Session(_)) {
        return Err(error(
            StatusCode::FORBIDDEN,
            "session_required",
            "Browser session required",
        ));
    }
    Ok(value)
}

#[utoipa::path(get,path="/admin/users/{id}/sessions",tag="administration",params(("id"=i64,Path),SessionQuery),responses((status=200,description="Active sessions, most recently used first. Older sessions have no login IP or browser label.",body=AdminSessionPage),(status=400,description="Invalid parameters",body=crate::http::errors::ProblemDetails),(status=401,description="Authentication required",body=crate::http::errors::ProblemDetails),(status=403,description="Administrator browser session with access to this account required",body=crate::http::errors::ProblemDetails),(status=404,description="Account or session unavailable",body=crate::http::errors::ProblemDetails),(status=500,description="Internal error",body=crate::http::errors::ProblemDetails)),security(("sessionCookie"=[])))]
#[get("/admin/users/{id}/sessions")]
pub(crate) async fn admin_sessions(
    req: HttpRequest,
    services: web::Data<PasteService>,
    id: web::Path<i64>,
    q: web::Query<SessionQuery>,
) -> HttpResponse {
    let actor = match principal(&services, &req)
        .await
        .and_then(require_auth)
        .and_then(browser_admin)
    {
        Ok(a) => a,
        Err(e) => return e,
    };
    let (page, page_size) = match contract::page_parameters(q.page, q.page_size, 25) {
        Ok(p) => p,
        Err(m) => return error(StatusCode::BAD_REQUEST, "invalid_query", m),
    };
    let rows = match accounts::active_sessions(&services.storage, *id, management_authority(&actor))
        .await
    {
        Ok(v) => v,
        Err(e) => return domain_error(e),
    };
    let total_items = rows.len() as i64;
    let items = rows
        .into_iter()
        .skip((page - 1).saturating_mul(page_size) as usize)
        .take(page_size as usize)
        .map(|s| SessionRow {
            id: s.id,
            current: matches!(&actor,Principal::Session(a) if a.session_id==s.id),
            client_label: s.client_label,
            login_ip: s.login_ip,
            created_at: contract::format_timestamp(s.created_at),
            last_used_at: contract::format_timestamp(s.last_used_at),
            expires_at: contract::format_timestamp(s.expires_at),
        })
        .collect();
    HttpResponse::Ok()
        .insert_header(("Cache-Control", "no-store"))
        .json(AdminSessionPage {
            items,
            pagination: contract::Pagination {
                page,
                page_size,
                total_items,
                total_pages: contract::total_pages(total_items, page_size),
            },
        })
}

#[utoipa::path(delete,path="/admin/users/{id}/sessions/{session_id}",tag="administration",params(("id"=i64,Path),("session_id"=i64,Path),("X-CSRF-Token"=String,Header)),responses((status=204,description="Session signed out"),(status=400,description="Invalid parameters",body=crate::http::errors::ProblemDetails),(status=401,description="Authentication required",body=crate::http::errors::ProblemDetails),(status=403,description="Administrator browser session with access to this account required",body=crate::http::errors::ProblemDetails),(status=404,description="Account or session unavailable",body=crate::http::errors::ProblemDetails),(status=500,description="Internal error",body=crate::http::errors::ProblemDetails)),security(("sessionCookie"=[])))]
#[delete("/admin/users/{id}/sessions/{session_id}")]
pub(crate) async fn admin_revoke_session(
    req: HttpRequest,
    services: web::Data<PasteService>,
    path: web::Path<(i64, i64)>,
) -> HttpResponse {
    let actor = match principal(&services, &req)
        .await
        .and_then(|p| require_mutation(&services, &req, p))
        .and_then(browser_admin)
    {
        Ok(a) => a,
        Err(e) => return e,
    };
    let (id, session) = path.into_inner();
    if let Err(e) =
        accounts::revoke_session(&services.storage, id, session, management_authority(&actor)).await
    {
        return domain_error(e);
    }
    let _ = crate::instance::audit::record(
        &services.storage,
        &actor,
        "user.session_revoked",
        "user",
        Some(id.to_string()),
        None,
        serde_json::json!({"session_id":session}),
    )
    .await;
    HttpResponse::NoContent().finish()
}
