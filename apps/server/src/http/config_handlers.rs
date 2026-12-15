use axum::{
    extract::{Path, Query, State},
    Json,
};
use chrono::Utc;
use serde::Deserialize;
use uuid::Uuid;

use crate::application::{
    config_service::validate_config_value,
    deployment_service::rollback_to_revision,
    secret_crypto::{prepare_input, reveal_snapshot},
    AppState,
};
use crate::domain::{
    assignment::AssignmentTargetType,
    auth::Permission,
    config::{
        compute_snapshot_diff, ConfigDataType, ConfigDefinition, ConfigProfile, ConfigRevision,
        DiffEntry, ProfileStatus, RiskLevel,
    },
    deployment::Deployment,
    operations::AuditLog,
};
use crate::middleware::auth::{require_permission, AuthUser};
use crate::shared::{
    compute_sha256_json, ApiResponse, AppError, PaginatedResponse, PaginationQuery,
};

#[derive(Debug, Deserialize)]
pub struct ConfigListQuery {
    pub page: Option<u64>,
    pub page_size: Option<u64>,
    pub search: Option<String>,
    pub category: Option<String>,
    pub active_only: Option<bool>,
}

pub async fn list_configurations(
    State(state): State<AppState>,
    AuthUser(user): AuthUser,
    Query(q): Query<ConfigListQuery>,
) -> Result<Json<ApiResponse<PaginatedResponse<ConfigDefinition>>>, AppError> {
    require_permission(&user, Permission::ViewConfiguration)?;
    let pq = PaginationQuery {
        page: q.page,
        page_size: q.page_size,
        search: q.search,
        sort_by: None,
        sort_dir: None,
    };
    let page = state
        .repos
        .configs
        .list_definitions(&pq, q.category, q.active_only)
        .await?;
    Ok(Json(ApiResponse::ok(page)))
}

#[derive(Debug, Deserialize)]
pub struct CreateConfigRequest {
    pub key: String,
    pub display_name: String,
    pub description: String,
    pub category: String,
    pub data_type: ConfigDataType,
    pub default_value: serde_json::Value,
    pub validation_rules: Option<serde_json::Value>,
    pub is_required: Option<bool>,
    pub is_sensitive: Option<bool>,
    pub requires_restart: Option<bool>,
    pub risk_level: Option<RiskLevel>,
    pub min_app_version_code: Option<i64>,
}

pub async fn create_configuration(
    State(state): State<AppState>,
    AuthUser(user): AuthUser,
    Json(req): Json<CreateConfigRequest>,
) -> Result<Json<ApiResponse<ConfigDefinition>>, AppError> {
    require_permission(&user, Permission::EditConfiguration)?;
    if req.key.trim().is_empty() || req.key.contains(' ') {
        return Err(AppError::Validation(
            "Configuration key must be non-empty without spaces".to_string(),
        ));
    }
    let now = Utc::now();
    let def = ConfigDefinition {
        id: format!("cfg-{}", Uuid::new_v4()),
        key: req.key,
        display_name: req.display_name,
        description: req.description,
        category: req.category,
        data_type: req.data_type,
        default_value: req.default_value,
        validation_rules: req
            .validation_rules
            .unwrap_or_else(|| serde_json::json!({})),
        is_required: req.is_required.unwrap_or(false),
        is_sensitive: req.is_sensitive.unwrap_or(false),
        requires_restart: req.requires_restart.unwrap_or(false),
        risk_level: req.risk_level.unwrap_or(RiskLevel::Low),
        min_app_version_code: req.min_app_version_code,
        is_active: true,
        version: 1,
        created_by: user.email.clone(),
        updated_by: user.email.clone(),
        created_at: now,
        updated_at: now,
    };
    validate_config_value(&def, &def.default_value)?;
    let created = state.repos.configs.create_definition(def).await?;

    state
        .repos
        .audits
        .record_audit(AuditLog {
            id: Uuid::new_v4().to_string(),
            actor_id: user.id,
            actor_email: user.email,
            actor_role: user.role.as_str().to_string(),
            action: "CONFIG_DEFINITION_CREATED".to_string(),
            resource_type: "config_definition".to_string(),
            resource_id: created.id.clone(),
            details: serde_json::json!({ "key": created.key }),
            request_id: None,
            simulated: false,
            created_at: now,
        })
        .await?;

    Ok(Json(ApiResponse::ok(created)))
}

#[derive(Debug, Deserialize)]
pub struct UpdateConfigRequest {
    pub display_name: Option<String>,
    pub description: Option<String>,
    pub category: Option<String>,
    pub default_value: Option<serde_json::Value>,
    pub is_active: Option<bool>,
    pub requires_restart: Option<bool>,
    pub risk_level: Option<RiskLevel>,
}

pub async fn update_configuration(
    State(state): State<AppState>,
    AuthUser(user): AuthUser,
    Path(id): Path<String>,
    Json(req): Json<UpdateConfigRequest>,
) -> Result<Json<ApiResponse<ConfigDefinition>>, AppError> {
    require_permission(&user, Permission::EditConfiguration)?;
    let mut existing = state
        .repos
        .configs
        .get_definition_by_id(&id)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("Configuration '{}' not found", id)))?;

    if let Some(v) = req.display_name {
        existing.display_name = v;
    }
    if let Some(v) = req.description {
        existing.description = v;
    }
    if let Some(v) = req.category {
        existing.category = v;
    }
    if let Some(v) = req.default_value {
        validate_config_value(&existing, &v)?;
        existing.default_value = v;
    }
    if let Some(v) = req.is_active {
        existing.is_active = v;
    }
    if let Some(v) = req.requires_restart {
        existing.requires_restart = v;
    }
    if let Some(v) = req.risk_level {
        existing.risk_level = v;
    }
    existing.version += 1;
    existing.updated_by = user.email.clone();
    existing.updated_at = Utc::now();

    let updated = state.repos.configs.update_definition(existing).await?;
    state
        .repos
        .audits
        .record_audit(AuditLog {
            id: Uuid::new_v4().to_string(),
            actor_id: user.id,
            actor_email: user.email,
            actor_role: user.role.as_str().to_string(),
            action: "CONFIG_DEFINITION_UPDATED".to_string(),
            resource_type: "config_definition".to_string(),
            resource_id: updated.id.clone(),
            details: serde_json::json!({ "key": updated.key, "version": updated.version }),
            request_id: None,
            simulated: false,
            created_at: Utc::now(),
        })
        .await?;

    Ok(Json(ApiResponse::ok(updated)))
}

pub async fn delete_configuration(
    State(state): State<AppState>,
    AuthUser(user): AuthUser,
    Path(id): Path<String>,
) -> Result<Json<ApiResponse<serde_json::Value>>, AppError> {
    require_permission(&user, Permission::EditConfiguration)?;
    state.repos.configs.delete_definition(&id).await?;
    Ok(Json(ApiResponse::ok(
        serde_json::json!({ "deleted": true, "id": id }),
    )))
}

// Profiles
pub async fn list_profiles(
    State(state): State<AppState>,
    AuthUser(user): AuthUser,
    Query(q): Query<PaginationQuery>,
) -> Result<Json<ApiResponse<PaginatedResponse<ConfigProfile>>>, AppError> {
    require_permission(&user, Permission::ViewConfiguration)?;
    Ok(Json(ApiResponse::ok(
        state.repos.profiles.list_profiles(&q).await?,
    )))
}

#[derive(Debug, Deserialize)]
pub struct CreateProfileRequest {
    pub name: String,
    pub description: String,
    pub values: serde_json::Map<String, serde_json::Value>,
}

pub async fn create_profile(
    State(state): State<AppState>,
    AuthUser(user): AuthUser,
    Json(mut req): Json<CreateProfileRequest>,
) -> Result<Json<ApiResponse<ConfigProfile>>, AppError> {
    require_permission(&user, Permission::EditConfiguration)?;
    let definitions = state.repos.configs.all_active_definitions().await?;
    prepare_input(&mut req.values, &definitions)?;
    let now = Utc::now();
    let profile = ConfigProfile {
        id: format!("prof-{}", Uuid::new_v4()),
        name: req.name,
        description: req.description,
        status: ProfileStatus::Draft,
        current_revision: 1,
        values: req.values,
        created_by: user.email.clone(),
        updated_by: user.email,
        created_at: now,
        updated_at: now,
    };
    Ok(Json(ApiResponse::ok(
        state.repos.profiles.create_profile(profile).await?,
    )))
}

#[derive(Debug, Deserialize)]
pub struct UpdateProfileRequest {
    pub name: Option<String>,
    pub description: Option<String>,
    pub values: Option<serde_json::Map<String, serde_json::Value>>,
    pub status: Option<ProfileStatus>,
}

pub async fn update_profile(
    State(state): State<AppState>,
    AuthUser(user): AuthUser,
    Path(id): Path<String>,
    Json(req): Json<UpdateProfileRequest>,
) -> Result<Json<ApiResponse<ConfigProfile>>, AppError> {
    require_permission(&user, Permission::EditConfiguration)?;
    let mut prof = state
        .repos
        .profiles
        .get_profile(&id)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("Profile '{}' not found", id)))?;

    if prof.status == ProfileStatus::Published && req.values.is_some() {
        return Err(AppError::Conflict(
            "Published profiles are immutable. Create a new revision or duplicate the profile."
                .to_string(),
        ));
    }

    if let Some(n) = req.name {
        prof.name = n;
    }
    if let Some(d) = req.description {
        prof.description = d;
    }
    if let Some(mut v) = req.values {
        let definitions = state.repos.configs.all_active_definitions().await?;
        prepare_input(&mut v, &definitions)?;
        prof.values = v;
    }
    if let Some(s) = req.status {
        prof.status = s;
    }
    prof.updated_by = user.email;
    prof.updated_at = Utc::now();

    Ok(Json(ApiResponse::ok(
        state.repos.profiles.update_profile(prof).await?,
    )))
}

#[derive(Debug, Deserialize)]
pub struct PublishProfileRequest {
    pub change_reason: Option<String>,
}

pub async fn publish_profile(
    State(state): State<AppState>,
    AuthUser(user): AuthUser,
    Path(id): Path<String>,
    Json(req): Json<PublishProfileRequest>,
) -> Result<Json<ApiResponse<ConfigRevision>>, AppError> {
    require_permission(&user, Permission::PublishConfiguration)?;
    let mut prof = state
        .repos
        .profiles
        .get_profile(&id)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("Profile '{}' not found", id)))?;

    let ver = state.repos.profiles.next_revision_number().await?;
    let snap = serde_json::Value::Object(prof.values.clone());
    let now = Utc::now();

    let rev = ConfigRevision {
        id: format!("rev-{:04}", ver),
        profile_id: Some(prof.id.clone()),
        version_number: ver,
        snapshot: snap.clone(),
        previous_revision_id: None,
        changed_parameters: compute_snapshot_diff(&serde_json::Map::new(), &prof.values),
        created_by: user.email.clone(),
        change_reason: req
            .change_reason
            .unwrap_or_else(|| format!("Published profile '{}'", prof.name)),
        deployment_target_summary: None,
        checksum: compute_sha256_json(&reveal_snapshot(
            &snap,
            &state.repos.configs.all_active_definitions().await?,
        )?),
        created_at: now,
    };

    prof.status = ProfileStatus::Published;
    prof.current_revision = ver;
    prof.updated_by = user.email.clone();
    prof.updated_at = now;
    state.repos.profiles.update_profile(prof).await?;

    let created_rev = state.repos.profiles.create_revision(rev).await?;
    Ok(Json(ApiResponse::ok(created_rev)))
}

pub async fn duplicate_profile(
    State(state): State<AppState>,
    AuthUser(user): AuthUser,
    Path(id): Path<String>,
) -> Result<Json<ApiResponse<ConfigProfile>>, AppError> {
    require_permission(&user, Permission::EditConfiguration)?;
    let source = state
        .repos
        .profiles
        .get_profile(&id)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("Profile '{}' not found", id)))?;
    let now = Utc::now();
    let copy = ConfigProfile {
        id: format!("prof-{}", Uuid::new_v4()),
        name: format!("{} (Copy)", source.name),
        description: source.description,
        status: ProfileStatus::Draft,
        current_revision: 1,
        values: source.values,
        created_by: user.email.clone(),
        updated_by: user.email,
        created_at: now,
        updated_at: now,
    };
    Ok(Json(ApiResponse::ok(
        state.repos.profiles.create_profile(copy).await?,
    )))
}

// Revisions & Rollback
#[derive(Debug, Deserialize)]
pub struct RevisionListQuery {
    pub page: Option<u64>,
    pub page_size: Option<u64>,
    pub profile_id: Option<String>,
}

pub async fn list_revisions(
    State(state): State<AppState>,
    AuthUser(user): AuthUser,
    Query(q): Query<RevisionListQuery>,
) -> Result<Json<ApiResponse<PaginatedResponse<ConfigRevision>>>, AppError> {
    require_permission(&user, Permission::ViewConfiguration)?;
    let pq = PaginationQuery {
        page: q.page,
        page_size: q.page_size,
        search: None,
        sort_by: None,
        sort_dir: None,
    };
    Ok(Json(ApiResponse::ok(
        state
            .repos
            .profiles
            .list_revisions(&pq, q.profile_id)
            .await?,
    )))
}

#[derive(Debug, Deserialize)]
pub struct DiffQuery {
    pub base_id: String,
    pub target_id: String,
}

pub async fn diff_revisions(
    State(state): State<AppState>,
    AuthUser(user): AuthUser,
    Query(q): Query<DiffQuery>,
) -> Result<Json<ApiResponse<Vec<DiffEntry>>>, AppError> {
    require_permission(&user, Permission::ViewConfiguration)?;
    let base = state
        .repos
        .profiles
        .get_revision(&q.base_id)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("Base revision '{}' not found", q.base_id)))?;
    let target = state
        .repos
        .profiles
        .get_revision(&q.target_id)
        .await?
        .ok_or_else(|| {
            AppError::NotFound(format!("Target revision '{}' not found", q.target_id))
        })?;

    let empty = serde_json::Map::new();
    let base_map = base.snapshot.as_object().unwrap_or(&empty);
    let target_map = target.snapshot.as_object().unwrap_or(&empty);
    Ok(Json(ApiResponse::ok(compute_snapshot_diff(
        base_map, target_map,
    ))))
}

#[derive(Debug, Deserialize)]
pub struct RollbackRequest {
    pub target_type: AssignmentTargetType,
    pub target_ids: Vec<String>,
    pub reason: String,
}

pub async fn rollback_revision(
    State(state): State<AppState>,
    AuthUser(user): AuthUser,
    Path(id): Path<String>,
    Json(req): Json<RollbackRequest>,
) -> Result<Json<ApiResponse<Deployment>>, AppError> {
    require_permission(&user, Permission::RollbackConfiguration)?;
    let dep = rollback_to_revision(
        &state,
        &id,
        req.target_type,
        req.target_ids,
        req.reason,
        user.id,
        user.email,
        user.role.as_str().to_string(),
    )
    .await?;
    Ok(Json(ApiResponse::ok(dep)))
}
