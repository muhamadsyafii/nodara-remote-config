use axum::{
    extract::{Path, Query, State},
    Json,
};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::application::{
    deployment_service::{create_and_dispatch_deployment, CreateDeploymentInput},
    resolution_service::preview_assignment,
    secret_crypto::prepare_input,
    AppState,
};
use crate::domain::{
    assignment::{AssignmentPreview, AssignmentTargetType, ConfigAssignment},
    auth::Permission,
    deployment::{Deployment, DeploymentEvent, DeploymentTarget},
};
use crate::middleware::auth::{require_permission, AuthUser};
use crate::shared::{ApiResponse, AppError, PaginatedResponse, PaginationQuery};

pub async fn list_assignments(
    State(state): State<AppState>,
    AuthUser(user): AuthUser,
    Query(q): Query<PaginationQuery>,
) -> Result<Json<ApiResponse<PaginatedResponse<ConfigAssignment>>>, AppError> {
    require_permission(&user, Permission::ViewConfiguration)?;
    Ok(Json(ApiResponse::ok(
        state.repos.assignments.list_assignments(&q).await?,
    )))
}

#[derive(Debug, Deserialize)]
pub struct CreateAssignmentRequest {
    pub name: String,
    pub description: String,
    pub target_type: AssignmentTargetType,
    pub target_ids: Vec<String>,
    pub profile_id: Option<String>,
    pub config_values: serde_json::Map<String, serde_json::Value>,
    pub priority: i32,
}

pub async fn create_assignment(
    State(state): State<AppState>,
    AuthUser(user): AuthUser,
    Json(mut req): Json<CreateAssignmentRequest>,
) -> Result<Json<ApiResponse<ConfigAssignment>>, AppError> {
    require_permission(&user, Permission::EditConfiguration)?;
    let definitions = state.repos.configs.all_active_definitions().await?;
    prepare_input(&mut req.config_values, &definitions)?;
    let now = Utc::now();
    let asg = ConfigAssignment {
        id: format!("asg-{}", Uuid::new_v4()),
        name: req.name,
        description: req.description,
        target_type: req.target_type,
        target_ids: req.target_ids,
        profile_id: req.profile_id,
        config_values: req.config_values,
        priority: req.priority,
        is_active: true,
        created_by: user.email,
        created_at: now,
        updated_at: now,
    };
    Ok(Json(ApiResponse::ok(
        state.repos.assignments.create_assignment(asg).await?,
    )))
}

pub async fn delete_assignment(
    State(state): State<AppState>,
    AuthUser(user): AuthUser,
    Path(id): Path<String>,
) -> Result<Json<ApiResponse<serde_json::Value>>, AppError> {
    require_permission(&user, Permission::EditConfiguration)?;
    state.repos.assignments.delete_assignment(&id).await?;
    Ok(Json(ApiResponse::ok(
        serde_json::json!({ "deleted": true, "id": id }),
    )))
}

#[derive(Debug, Deserialize)]
pub struct PreviewAssignmentRequest {
    pub target_type: AssignmentTargetType,
    pub target_ids: Vec<String>,
    pub config_values: serde_json::Map<String, serde_json::Value>,
    pub priority: Option<i32>,
}

pub async fn preview_assignment_handler(
    State(state): State<AppState>,
    AuthUser(user): AuthUser,
    Json(mut req): Json<PreviewAssignmentRequest>,
) -> Result<Json<ApiResponse<AssignmentPreview>>, AppError> {
    require_permission(&user, Permission::ViewConfiguration)?;
    let definitions = state.repos.configs.all_active_definitions().await?;
    prepare_input(&mut req.config_values, &definitions)?;
    let mut preview = preview_assignment(
        &state.repos,
        req.target_type,
        req.target_ids,
        req.config_values,
        req.priority.unwrap_or(100),
    )
    .await?;
    for diff in &mut preview.changes_sample {
        if definitions
            .iter()
            .any(|d| d.key == diff.key && d.is_sensitive)
        {
            diff.old_value = diff
                .old_value
                .as_ref()
                .map(|_| serde_json::json!("[SECRET]"));
            diff.new_value = diff
                .new_value
                .as_ref()
                .map(|_| serde_json::json!("[SECRET]"));
        }
    }
    for conflict in &mut preview.conflicts {
        if definitions
            .iter()
            .any(|d| d.key == conflict.key && d.is_sensitive)
        {
            for assignment in &mut conflict.conflicting_assignments {
                assignment.value = serde_json::json!("[SECRET]");
            }
        }
    }
    Ok(Json(ApiResponse::ok(preview)))
}

pub async fn list_deployments(
    State(state): State<AppState>,
    AuthUser(user): AuthUser,
    Query(q): Query<PaginationQuery>,
) -> Result<Json<ApiResponse<PaginatedResponse<Deployment>>>, AppError> {
    require_permission(&user, Permission::ViewConfiguration)?;
    Ok(Json(ApiResponse::ok(
        state.repos.deployments.list_deployments(&q).await?,
    )))
}

#[derive(Debug, Serialize)]
pub struct DeploymentDetailResponse {
    pub deployment: Deployment,
    pub targets: PaginatedResponse<DeploymentTarget>,
    pub events: Vec<DeploymentEvent>,
}

pub async fn get_deployment_detail(
    State(state): State<AppState>,
    AuthUser(user): AuthUser,
    Path(id): Path<String>,
    Query(q): Query<PaginationQuery>,
) -> Result<Json<ApiResponse<DeploymentDetailResponse>>, AppError> {
    require_permission(&user, Permission::ViewConfiguration)?;
    let deployment = state
        .repos
        .deployments
        .get_deployment(&id)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("Deployment '{}' not found", id)))?;
    let targets = state
        .repos
        .deployments
        .list_deployment_targets(&id, &q)
        .await?;
    let events = state.repos.deployments.list_deployment_events(&id).await?;
    Ok(Json(ApiResponse::ok(DeploymentDetailResponse {
        deployment,
        targets,
        events,
    })))
}

#[derive(Debug, Deserialize)]
pub struct CreateDeploymentRequest {
    pub idempotency_key: Option<String>,
    pub target_type: AssignmentTargetType,
    pub target_ids: Vec<String>,
    pub profile_id: Option<String>,
    pub config_values: serde_json::Map<String, serde_json::Value>,
    pub change_reason: String,
}

pub async fn create_deployment(
    State(state): State<AppState>,
    AuthUser(user): AuthUser,
    Json(req): Json<CreateDeploymentRequest>,
) -> Result<Json<ApiResponse<Deployment>>, AppError> {
    require_permission(&user, Permission::PublishConfiguration)?;
    let dep = create_and_dispatch_deployment(
        &state,
        CreateDeploymentInput {
            idempotency_key: req
                .idempotency_key
                .unwrap_or_else(|| Uuid::new_v4().to_string()),
            target_type: req.target_type,
            target_ids: req.target_ids,
            profile_id: req.profile_id,
            config_values: req.config_values,
            change_reason: req.change_reason,
            actor_id: user.id,
            actor_email: user.email,
            actor_role: user.role.as_str().to_string(),
        },
    )
    .await?;
    Ok(Json(ApiResponse::ok(dep)))
}
