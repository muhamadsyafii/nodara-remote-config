use axum::{
    extract::{Path, Query, State},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::IntoResponse,
    Json,
};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::application::{auth_service, AppState};
use crate::domain::auth::{Permission, RoleDefinition, RoleName, UserPublic};
use crate::middleware::auth::{require_permission, AuthUser, SESSION_COOKIE_NAME};
use crate::shared::{ApiResponse, AppError, PaginatedResponse, PaginationQuery};

#[derive(Debug, Deserialize, ToSchema)]
pub struct LoginRequest {
    pub email: String,
    pub password: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct LoginResponse {
    pub user: UserPublic,
    pub csrf_token: String,
    pub token: String,
}

#[utoipa::path(
    post,
    path = "/api/v1/auth/login",
    request_body = LoginRequest,
    responses((status = 200, description = "Login successful"))
)]
pub async fn login(
    State(state): State<AppState>,
    Json(req): Json<LoginRequest>,
) -> Result<impl IntoResponse, AppError> {
    let (session, user) = auth_service::login(&state.repos, &req.email, &req.password).await?;

    let mut cookie = format!(
        "{}={}; HttpOnly; Path=/; SameSite=Lax; Max-Age=43200",
        SESSION_COOKIE_NAME, session.token
    );
    if state.config.cookie_secure {
        cookie.push_str("; Secure");
    }

    let mut headers = HeaderMap::new();
    if let Ok(val) = HeaderValue::from_str(&cookie) {
        headers.insert(header::SET_COOKIE, val);
    }

    Ok((
        StatusCode::OK,
        headers,
        Json(ApiResponse::ok(LoginResponse {
            user,
            csrf_token: session.csrf_token,
            token: session.token,
        })),
    ))
}

#[utoipa::path(
    post,
    path = "/api/v1/auth/logout",
    responses((status = 200, description = "Logged out"))
)]
pub async fn logout(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, AppError> {
    if let Some(cookie_hdr) = headers.get(header::COOKIE).and_then(|v| v.to_str().ok()) {
        for part in cookie_hdr.split(';') {
            let trimmed = part.trim();
            if let Some(tok) = trimmed.strip_prefix(&format!("{}=", SESSION_COOKIE_NAME)) {
                let _ = state.repos.users.delete_session(tok).await;
            }
        }
    }
    let mut resp_headers = HeaderMap::new();
    resp_headers.insert(
        header::SET_COOKIE,
        HeaderValue::from_static("rcp_session=; HttpOnly; Path=/; Max-Age=0; SameSite=Lax"),
    );
    Ok((
        StatusCode::OK,
        resp_headers,
        Json(ApiResponse::ok(serde_json::json!({ "logged_out": true }))),
    ))
}

#[utoipa::path(
    get,
    path = "/api/v1/auth/me",
    responses((status = 200, description = "Current authenticated user"))
)]
pub async fn me(AuthUser(user): AuthUser) -> Json<ApiResponse<UserPublic>> {
    Json(ApiResponse::ok(user))
}

pub async fn list_users(
    State(state): State<AppState>,
    AuthUser(user): AuthUser,
    Query(query): Query<PaginationQuery>,
) -> Result<Json<ApiResponse<PaginatedResponse<UserPublic>>>, AppError> {
    require_permission(&user, Permission::ManageUsers)?;
    let page = state.repos.users.list_users(&query).await?;
    let mapped = PaginatedResponse {
        items: page.items.iter().map(UserPublic::from).collect(),
        total: page.total,
        page: page.page,
        page_size: page.page_size,
        total_pages: page.total_pages,
    };
    Ok(Json(ApiResponse::ok(mapped)))
}

#[derive(Debug, Deserialize)]
pub struct CreateUserRequest {
    pub email: String,
    pub display_name: String,
    pub password: String,
    pub role: RoleName,
}

pub async fn create_user(
    State(state): State<AppState>,
    AuthUser(actor): AuthUser,
    Json(req): Json<CreateUserRequest>,
) -> Result<Json<ApiResponse<UserPublic>>, AppError> {
    let created = auth_service::create_user(
        &state.repos,
        &actor,
        req.email,
        req.display_name,
        req.password,
        req.role,
    )
    .await?;
    Ok(Json(ApiResponse::ok(created)))
}

#[derive(Debug, Deserialize)]
pub struct UpdateUserStatusRequest {
    pub is_active: bool,
    pub role: Option<RoleName>,
}

pub async fn update_user(
    State(state): State<AppState>,
    AuthUser(actor): AuthUser,
    Path(id): Path<String>,
    Json(req): Json<UpdateUserStatusRequest>,
) -> Result<Json<ApiResponse<UserPublic>>, AppError> {
    require_permission(&actor, Permission::ManageUsers)?;
    let mut target = state
        .repos
        .users
        .find_user_by_id(&id)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("User '{}' not found", id)))?;
    target.is_active = req.is_active;
    if let Some(r) = req.role {
        target.role = r;
    }
    target.updated_at = chrono::Utc::now();
    let updated = state.repos.users.update_user(target).await?;
    Ok(Json(ApiResponse::ok(UserPublic::from(&updated))))
}

pub async fn list_roles(AuthUser(_user): AuthUser) -> Json<ApiResponse<Vec<RoleDefinition>>> {
    let roles = vec![
        RoleDefinition {
            name: RoleName::SuperAdmin,
            description: "Full platform administration including user & role management."
                .to_string(),
            permissions: RoleName::SuperAdmin.permissions(),
        },
        RoleDefinition {
            name: RoleName::Admin,
            description: "Full fleet, configuration, deployment, and audit management.".to_string(),
            permissions: RoleName::Admin.permissions(),
        },
        RoleDefinition {
            name: RoleName::Operator,
            description: "Manage devices, edit/publish configurations, and run remote commands."
                .to_string(),
            permissions: RoleName::Operator.permissions(),
        },
        RoleDefinition {
            name: RoleName::Viewer,
            description: "Read-only access to devices, configurations, and audit logs.".to_string(),
            permissions: RoleName::Viewer.permissions(),
        },
    ];
    Json(ApiResponse::ok(roles))
}
