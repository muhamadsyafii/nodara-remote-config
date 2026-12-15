use argon2::{password_hash::PasswordVerifier, Argon2, PasswordHash};
use axum::{
    extract::FromRequestParts,
    http::{header, request::Parts},
};
use chrono::Utc;

use crate::application::AppState;
use crate::domain::auth::{Permission, UserPublic};
use crate::shared::AppError;

pub const SESSION_COOKIE_NAME: &str = "rcp_session";

#[derive(Debug, Clone)]
pub struct AuthUser(pub UserPublic);

impl FromRequestParts<AppState> for AuthUser {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let mut token: Option<String> = None;

        // 1. Check Authorization: Bearer <token>
        if let Some(auth_header) = parts.headers.get(header::AUTHORIZATION) {
            if let Ok(auth_str) = auth_header.to_str() {
                if let Some(stripped) = auth_str.strip_prefix("Bearer ") {
                    token = Some(stripped.trim().to_string());
                }
            }
        }

        // 2. Check HttpOnly cookie
        if token.is_none() {
            if let Some(cookie_header) = parts.headers.get(header::COOKIE) {
                if let Ok(cookie_str) = cookie_header.to_str() {
                    for part in cookie_str.split(';') {
                        let trimmed = part.trim();
                        if let Some(val) =
                            trimmed.strip_prefix(&format!("{}=", SESSION_COOKIE_NAME))
                        {
                            token = Some(val.to_string());
                            break;
                        }
                    }
                }
            }
        }

        let token =
            token.ok_or_else(|| AppError::Unauthorized("Authentication required".to_string()))?;

        let session = state
            .repos
            .users
            .get_session(&token)
            .await?
            .ok_or_else(|| AppError::Unauthorized("Invalid or expired session".to_string()))?;

        if session.expires_at < Utc::now() {
            let _ = state.repos.users.delete_session(&token).await;
            return Err(AppError::Unauthorized("Session expired".to_string()));
        }

        let user = state
            .repos
            .users
            .find_user_by_id(&session.user_id)
            .await?
            .ok_or_else(|| AppError::Unauthorized("User no longer exists".to_string()))?;

        if !user.is_active {
            return Err(AppError::Forbidden(
                "User account is deactivated".to_string(),
            ));
        }

        Ok(AuthUser(UserPublic::from(&user)))
    }
}

pub fn require_permission(user: &UserPublic, perm: Permission) -> Result<(), AppError> {
    if user.permissions.contains(&perm) {
        Ok(())
    } else {
        Err(AppError::Forbidden(format!(
            "Permission '{:?}' is required for this operation",
            perm
        )))
    }
}

/// Separate authentication extractor for Android Device API endpoints (`/api/v1/device/*`).
/// Expects `X-Device-Token` header and `X-Device-Id` header.
#[derive(Debug, Clone)]
pub struct DevicePrincipal {
    pub device_id: String,
}

impl FromRequestParts<AppState> for DevicePrincipal {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let device_id = parts
            .headers
            .get("x-device-id")
            .and_then(|v| v.to_str().ok())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .ok_or_else(|| AppError::Unauthorized("Missing X-Device-Id header".to_string()))?;

        let device_token = parts
            .headers
            .get("x-device-token")
            .and_then(|v| v.to_str().ok())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .ok_or_else(|| AppError::Unauthorized("Missing X-Device-Token header".to_string()))?;

        let token_hash = state
            .repos
            .devices
            .active_device_token_hash(&device_id)
            .await?
            .ok_or_else(|| {
                AppError::Unauthorized("Unknown or inactive device credential".to_string())
            })?;
        let parsed = PasswordHash::new(&token_hash).map_err(|_| {
            AppError::Internal("Stored device credential hash is invalid".to_string())
        })?;
        Argon2::default()
            .verify_password(device_token.as_bytes(), &parsed)
            .map_err(|_| AppError::Unauthorized("Invalid device credential".to_string()))?;

        Ok(DevicePrincipal { device_id })
    }
}
