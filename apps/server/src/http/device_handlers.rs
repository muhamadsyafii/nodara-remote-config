use axum::{
    extract::{Path, Query, State},
    Json,
};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::application::{
    deployment_service::{process_device_ack, AckInput},
    resolution_service::resolve_device_config,
    AppState,
};
use crate::domain::{
    assignment::ResolvedParam,
    auth::Permission,
    deployment::PerDeviceStatus,
    device::{
        ConnectionStatus, Device, DeviceActivityEntry, DeviceConfigDesired, DeviceConfigReported,
        DeviceGroup, GroupType, SyncStatus,
    },
    operations::AuditLog,
};
use crate::middleware::auth::{require_permission, AuthUser, DevicePrincipal};
use crate::shared::{ApiResponse, AppError, PaginatedResponse, PaginationQuery};

#[derive(Debug, Deserialize)]
pub struct DeviceListQuery {
    pub page: Option<u64>,
    pub page_size: Option<u64>,
    pub search: Option<String>,
    pub connection_status: Option<ConnectionStatus>,
    pub sync_status: Option<SyncStatus>,
    pub group_id: Option<String>,
    pub simulated_only: Option<bool>,
}

pub async fn list_devices(
    State(state): State<AppState>,
    AuthUser(user): AuthUser,
    Query(q): Query<DeviceListQuery>,
) -> Result<Json<ApiResponse<PaginatedResponse<Device>>>, AppError> {
    require_permission(&user, Permission::ViewDevices)?;
    let pq = PaginationQuery {
        page: q.page,
        page_size: q.page_size,
        search: q.search,
        sort_by: None,
        sort_dir: None,
    };
    let page = state
        .repos
        .devices
        .list_devices(
            &pq,
            q.connection_status,
            q.sync_status,
            q.group_id,
            q.simulated_only,
        )
        .await?;
    Ok(Json(ApiResponse::ok(page)))
}

#[derive(Debug, Serialize)]
pub struct DeviceDetailResponse {
    pub device: Device,
    pub desired_config: Option<DeviceConfigDesired>,
    pub reported_config: Option<DeviceConfigReported>,
    pub effective_config: Vec<ResolvedParam>,
    pub activities: Vec<DeviceActivityEntry>,
}

pub async fn get_device_detail(
    State(state): State<AppState>,
    AuthUser(user): AuthUser,
    Path(id): Path<String>,
) -> Result<Json<ApiResponse<DeviceDetailResponse>>, AppError> {
    require_permission(&user, Permission::ViewDevices)?;
    let device = state
        .repos
        .devices
        .get_device(&id)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("Device '{}' not found", id)))?;

    let desired_config = state
        .repos
        .devices
        .get_desired_config(&device.device_id)
        .await?;
    let reported_config = state
        .repos
        .devices
        .get_reported_config(&device.device_id)
        .await?;
    let definitions = state.repos.configs.all_active_definitions().await?;
    let assignments = state.repos.assignments.all_active_assignments().await?;
    let (effective_config, _) = resolve_device_config(&device, &definitions, &assignments);
    let activities = state
        .repos
        .devices
        .list_device_activities(&device.device_id, 50)
        .await?;

    Ok(Json(ApiResponse::ok(DeviceDetailResponse {
        device,
        desired_config,
        reported_config,
        effective_config,
        activities,
    })))
}

#[derive(Debug, Deserialize)]
pub struct CreateDeviceRequest {
    pub device_id: String,
    pub name: String,
    pub model: String,
    pub manufacturer: String,
    pub android_version: String,
    pub app_version: String,
    pub app_version_code: i64,
    pub location: String,
    pub tags: Option<Vec<String>>,
    pub group_ids: Option<Vec<String>>,
}

pub async fn create_device(
    State(state): State<AppState>,
    AuthUser(user): AuthUser,
    Json(req): Json<CreateDeviceRequest>,
) -> Result<Json<ApiResponse<Device>>, AppError> {
    require_permission(&user, Permission::ManageDevices)?;
    if !crate::transport::mqtt_transport::valid_device_id(&req.device_id) {
        return Err(AppError::Validation(
            "Device ID must be 1-128 characters using letters, digits, '-' or '_'".into(),
        ));
    }
    let now = Utc::now();
    let device = Device {
        id: format!("dev-{}", Uuid::new_v4()),
        device_id: req.device_id,
        name: req.name,
        model: req.model,
        manufacturer: req.manufacturer,
        android_version: req.android_version,
        app_version: req.app_version,
        app_version_code: req.app_version_code,
        location: req.location,
        ip_address: None,
        tags: req.tags.unwrap_or_default(),
        group_ids: req.group_ids.unwrap_or_default(),
        connection_status: ConnectionStatus::Unknown,
        sync_status: SyncStatus::Unknown,
        desired_version: 0,
        reported_version: 0,
        last_seen_at: None,
        last_config_sync_at: None,
        is_active: true,
        is_simulated: false,
        registered_at: now,
        updated_at: now,
    };
    let created = state.repos.devices.create_device(device).await?;
    state
        .repos
        .audits
        .record_audit(AuditLog {
            id: Uuid::new_v4().to_string(),
            actor_id: user.id,
            actor_email: user.email,
            actor_role: user.role.as_str().to_string(),
            action: "DEVICE_REGISTERED".to_string(),
            resource_type: "device".to_string(),
            resource_id: created.device_id.clone(),
            details: serde_json::json!({ "name": created.name }),
            request_id: None,
            simulated: false,
            created_at: now,
        })
        .await?;
    Ok(Json(ApiResponse::ok(created)))
}

#[derive(Debug, Deserialize)]
pub struct UpdateDeviceRequest {
    pub name: Option<String>,
    pub location: Option<String>,
    pub tags: Option<Vec<String>>,
    pub group_ids: Option<Vec<String>>,
    pub is_active: Option<bool>,
}

pub async fn update_device(
    State(state): State<AppState>,
    AuthUser(user): AuthUser,
    Path(id): Path<String>,
    Json(req): Json<UpdateDeviceRequest>,
) -> Result<Json<ApiResponse<Device>>, AppError> {
    require_permission(&user, Permission::ManageDevices)?;
    let mut dev = state
        .repos
        .devices
        .get_device(&id)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("Device '{}' not found", id)))?;

    if let Some(v) = req.name {
        dev.name = v;
    }
    if let Some(v) = req.location {
        dev.location = v;
    }
    if let Some(v) = req.tags {
        dev.tags = v;
    }
    if let Some(v) = req.group_ids {
        dev.group_ids = v;
    }
    if let Some(v) = req.is_active {
        dev.is_active = v;
    }
    dev.updated_at = Utc::now();

    let updated = state.repos.devices.update_device(dev).await?;
    Ok(Json(ApiResponse::ok(updated)))
}

pub async fn delete_device(
    State(state): State<AppState>,
    AuthUser(user): AuthUser,
    Path(id): Path<String>,
) -> Result<Json<ApiResponse<serde_json::Value>>, AppError> {
    require_permission(&user, Permission::ManageDevices)?;
    state.repos.devices.delete_device(&id).await?;
    Ok(Json(ApiResponse::ok(
        serde_json::json!({ "deleted": true, "id": id }),
    )))
}

// Device Groups
pub async fn list_groups(
    State(state): State<AppState>,
    AuthUser(user): AuthUser,
    Query(q): Query<PaginationQuery>,
) -> Result<Json<ApiResponse<PaginatedResponse<DeviceGroup>>>, AppError> {
    require_permission(&user, Permission::ViewDevices)?;
    Ok(Json(ApiResponse::ok(
        state.repos.devices.list_groups(&q).await?,
    )))
}

#[derive(Debug, Deserialize)]
pub struct CreateGroupRequest {
    pub name: String,
    pub description: String,
    pub group_type: GroupType,
    pub member_device_ids: Option<Vec<String>>,
}

pub async fn create_group(
    State(state): State<AppState>,
    AuthUser(user): AuthUser,
    Json(req): Json<CreateGroupRequest>,
) -> Result<Json<ApiResponse<DeviceGroup>>, AppError> {
    require_permission(&user, Permission::ManageDevices)?;
    let now = Utc::now();
    let member_ids = req.member_device_ids.unwrap_or_default();
    let group = DeviceGroup {
        id: format!("grp-{}", Uuid::new_v4()),
        name: req.name,
        description: req.description,
        group_type: req.group_type,
        member_device_ids: member_ids.clone(),
        created_by: user.email,
        created_at: now,
        updated_at: now,
    };
    let created = state.repos.devices.create_group(group).await?;

    // Sync group membership onto devices
    for did in member_ids {
        if let Some(mut dev) = state.repos.devices.get_device(&did).await? {
            if !dev.group_ids.contains(&created.id) {
                dev.group_ids.push(created.id.clone());
                let _ = state.repos.devices.update_device(dev).await;
            }
        }
    }

    Ok(Json(ApiResponse::ok(created)))
}

#[derive(Debug, Deserialize)]
pub struct UpdateGroupMembersRequest {
    pub add_device_ids: Option<Vec<String>>,
    pub remove_device_ids: Option<Vec<String>>,
    pub name: Option<String>,
    pub description: Option<String>,
}

pub async fn update_group(
    State(state): State<AppState>,
    AuthUser(user): AuthUser,
    Path(id): Path<String>,
    Json(req): Json<UpdateGroupMembersRequest>,
) -> Result<Json<ApiResponse<DeviceGroup>>, AppError> {
    require_permission(&user, Permission::ManageDevices)?;
    let mut group = state
        .repos
        .devices
        .get_group(&id)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("Group '{}' not found", id)))?;

    if let Some(n) = req.name {
        group.name = n;
    }
    if let Some(d) = req.description {
        group.description = d;
    }

    if let Some(adds) = req.add_device_ids {
        for did in adds {
            if !group.member_device_ids.contains(&did) {
                group.member_device_ids.push(did.clone());
            }
            if let Some(mut dev) = state.repos.devices.get_device(&did).await? {
                if !dev.group_ids.contains(&group.id) {
                    dev.group_ids.push(group.id.clone());
                    let _ = state.repos.devices.update_device(dev).await;
                }
            }
        }
    }
    if let Some(removes) = req.remove_device_ids {
        for did in removes {
            group.member_device_ids.retain(|x| x != &did);
            if let Some(mut dev) = state.repos.devices.get_device(&did).await? {
                dev.group_ids.retain(|x| x != &group.id);
                let _ = state.repos.devices.update_device(dev).await;
            }
        }
    }

    group.updated_at = Utc::now();
    Ok(Json(ApiResponse::ok(
        state.repos.devices.update_group(group).await?,
    )))
}

pub async fn delete_group(
    State(state): State<AppState>,
    AuthUser(user): AuthUser,
    Path(id): Path<String>,
) -> Result<Json<ApiResponse<serde_json::Value>>, AppError> {
    require_permission(&user, Permission::ManageDevices)?;
    state.repos.devices.delete_group(&id).await?;
    Ok(Json(ApiResponse::ok(
        serde_json::json!({ "deleted": true, "id": id }),
    )))
}

// =========================================================================
// Future Android Device API Contract (`/api/v1/device/*`)
// =========================================================================

#[derive(Debug, Deserialize)]
pub struct DeviceRegisterPayload {
    pub name: Option<String>,
    pub model: String,
    pub manufacturer: String,
    pub android_version: String,
    pub app_version: String,
    pub app_version_code: i64,
    pub location: Option<String>,
}

pub async fn device_api_register(
    State(state): State<AppState>,
    principal: DevicePrincipal,
    Json(req): Json<DeviceRegisterPayload>,
) -> Result<Json<ApiResponse<Device>>, AppError> {
    let now = Utc::now();
    if let Some(mut existing) = state.repos.devices.get_device(&principal.device_id).await? {
        existing.app_version = req.app_version;
        existing.app_version_code = req.app_version_code;
        existing.connection_status = ConnectionStatus::Online;
        existing.last_seen_at = Some(now);
        existing.updated_at = now;
        return Ok(Json(ApiResponse::ok(
            state.repos.devices.update_device(existing).await?,
        )));
    }

    let device = Device {
        id: format!("dev-{}", Uuid::new_v4()),
        device_id: principal.device_id.clone(),
        name: req.name.unwrap_or_else(|| principal.device_id.clone()),
        model: req.model,
        manufacturer: req.manufacturer,
        android_version: req.android_version,
        app_version: req.app_version,
        app_version_code: req.app_version_code,
        location: req.location.unwrap_or_else(|| "Unassigned".to_string()),
        ip_address: None,
        tags: vec![],
        group_ids: vec![],
        connection_status: ConnectionStatus::Online,
        sync_status: SyncStatus::Unknown,
        desired_version: 0,
        reported_version: 0,
        last_seen_at: Some(now),
        last_config_sync_at: None,
        is_active: true,
        is_simulated: false,
        registered_at: now,
        updated_at: now,
    };
    Ok(Json(ApiResponse::ok(
        state.repos.devices.create_device(device).await?,
    )))
}

pub async fn device_api_desired_config(
    State(state): State<AppState>,
    principal: DevicePrincipal,
) -> Result<Json<ApiResponse<Option<DeviceConfigDesired>>>, AppError> {
    let desired = state
        .repos
        .devices
        .get_desired_config(&principal.device_id)
        .await?;
    Ok(Json(ApiResponse::ok(desired)))
}

#[derive(Debug, Deserialize)]
pub struct DeviceAckPayload {
    pub correlation_id: String,
    pub version_number: i64,
    pub status: PerDeviceStatus,
    pub checksum: String,
    pub error_message: Option<String>,
}

pub async fn device_api_ack(
    State(state): State<AppState>,
    principal: DevicePrincipal,
    Json(req): Json<DeviceAckPayload>,
) -> Result<Json<ApiResponse<serde_json::Value>>, AppError> {
    process_device_ack(
        &state,
        AckInput {
            device_id: principal.device_id,
            correlation_id: req.correlation_id,
            version_number: req.version_number,
            status: req.status,
            checksum: req.checksum,
            error_message: req.error_message,
            simulated: false,
        },
    )
    .await?;
    Ok(Json(ApiResponse::ok(
        serde_json::json!({ "acknowledged": true }),
    )))
}

pub async fn device_api_heartbeat(
    State(state): State<AppState>,
    principal: DevicePrincipal,
) -> Result<Json<ApiResponse<serde_json::Value>>, AppError> {
    if let Some(mut dev) = state.repos.devices.get_device(&principal.device_id).await? {
        dev.connection_status = ConnectionStatus::Online;
        dev.last_seen_at = Some(Utc::now());
        dev.updated_at = Utc::now();
        state.repos.devices.update_device(dev).await?;
    }
    Ok(Json(ApiResponse::ok(
        serde_json::json!({ "ok": true, "server_time": Utc::now() }),
    )))
}
