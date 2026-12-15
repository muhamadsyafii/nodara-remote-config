use argon2::{
    password_hash::{rand_core::OsRng, PasswordHasher, PasswordVerifier, SaltString},
    Argon2, PasswordHash,
};
use chrono::{Duration, Utc};
use uuid::Uuid;

use crate::domain::auth::{AuthSession, Permission, RoleName, User, UserPublic};
use crate::domain::operations::AuditLog;
use crate::repositories::Repositories;
use crate::shared::AppError;

pub async fn login(
    repos: &Repositories,
    email: &str,
    password: &str,
) -> Result<(AuthSession, UserPublic), AppError> {
    let user = repos
        .users
        .find_user_by_email(email)
        .await?
        .ok_or_else(|| AppError::Unauthorized("Invalid email or password".to_string()))?;

    if !user.is_active {
        return Err(AppError::Forbidden(
            "User account is deactivated".to_string(),
        ));
    }

    let parsed_hash = PasswordHash::new(&user.password_hash)
        .map_err(|_| AppError::Internal("Stored password hash is invalid".to_string()))?;

    Argon2::default()
        .verify_password(password.as_bytes(), &parsed_hash)
        .map_err(|_| AppError::Unauthorized("Invalid email or password".to_string()))?;

    let now = Utc::now();
    let session = AuthSession {
        token: Uuid::new_v4().to_string(),
        user_id: user.id.clone(),
        email: user.email.clone(),
        role: user.role.clone(),
        csrf_token: Uuid::new_v4().to_string(),
        expires_at: now + Duration::hours(12),
        created_at: now,
    };

    repos.users.create_session(session.clone()).await?;
    repos
        .audits
        .record_audit(AuditLog {
            id: Uuid::new_v4().to_string(),
            actor_id: user.id.clone(),
            actor_email: user.email.clone(),
            actor_role: user.role.as_str().to_string(),
            action: "USER_LOGIN".to_string(),
            resource_type: "auth".to_string(),
            resource_id: user.id.clone(),
            details: serde_json::json!({ "method": "password" }),
            request_id: None,
            simulated: false,
            created_at: now,
        })
        .await?;

    Ok((session, UserPublic::from(&user)))
}

pub async fn create_user(
    repos: &Repositories,
    actor: &UserPublic,
    email: String,
    display_name: String,
    password: String,
    role: RoleName,
) -> Result<UserPublic, AppError> {
    if !actor.permissions.contains(&Permission::ManageUsers) {
        return Err(AppError::Forbidden(
            "Missing ManageUsers permission".to_string(),
        ));
    }
    if password.len() < 8 {
        return Err(AppError::Validation(
            "Password must be at least 8 characters".to_string(),
        ));
    }
    let salt = SaltString::generate(&mut OsRng);
    let password_hash = Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map_err(|e| AppError::Internal(format!("Password hashing failed: {}", e)))?
        .to_string();

    let now = Utc::now();
    let user = User {
        id: format!("usr-{}", Uuid::new_v4()),
        email,
        display_name,
        password_hash,
        role,
        is_active: true,
        created_at: now,
        updated_at: now,
    };

    let created = repos.users.create_user(user).await?;
    repos
        .audits
        .record_audit(AuditLog {
            id: Uuid::new_v4().to_string(),
            actor_id: actor.id.clone(),
            actor_email: actor.email.clone(),
            actor_role: actor.role.as_str().to_string(),
            action: "USER_CREATED".to_string(),
            resource_type: "user".to_string(),
            resource_id: created.id.clone(),
            details: serde_json::json!({ "email": created.email, "role": created.role }),
            request_id: None,
            simulated: false,
            created_at: now,
        })
        .await?;

    Ok(UserPublic::from(&created))
}
