use axum::{
    extract::{Path, Query, State},
    Json,
};
use chrono::{Duration, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::application::{
    simulator_service::{
        generate_virtual_devices, run_device_simulation, SimulationAction, SimulationResult,
    },
    AppState,
};
use crate::config::AppMode;
use crate::domain::{
    auth::Permission,
    device::Device,
    operations::{
        ApplicationVersion, AuditLog, CommandStatus, CommandType, MqttMessageLog, OverviewMetrics,
        RemoteCommand, SimulatorSettings, SystemSetting,
    },
};
use crate::middleware::auth::{require_permission, AuthUser};
use crate::shared::{ApiResponse, AppError, PaginatedResponse, PaginationQuery};
use crate::transport::{
    MessageEnvelope, MqttTopicBuilder, TransportConnectionState, TransportStats,
};

pub async fn get_overview(
    State(state): State<AppState>,
    AuthUser(user): AuthUser,
) -> Result<Json<ApiResponse<OverviewMetrics>>, AppError> {
    require_permission(&user, Permission::ViewDevices)?;
    let metrics = state.repos.ops.get_overview_metrics().await?;
    Ok(Json(ApiResponse::ok(metrics)))
}

// Application Versions
pub async fn list_app_versions(
    State(state): State<AppState>,
    AuthUser(user): AuthUser,
    Query(q): Query<PaginationQuery>,
) -> Result<Json<ApiResponse<PaginatedResponse<ApplicationVersion>>>, AppError> {
    require_permission(&user, Permission::ViewConfiguration)?;
    Ok(Json(ApiResponse::ok(
        state.repos.ops.list_app_versions(&q).await?,
    )))
}

#[derive(Debug, Deserialize)]
pub struct CreateAppVersionRequest {
    pub app_name: String,
    pub version_name: String,
    pub version_code: i64,
    pub download_url: String,
    pub apk_checksum: String,
    pub release_notes: String,
    pub target_android_version: String,
    pub release_channel: String,
}

pub async fn create_app_version(
    State(state): State<AppState>,
    AuthUser(user): AuthUser,
    Json(req): Json<CreateAppVersionRequest>,
) -> Result<Json<ApiResponse<ApplicationVersion>>, AppError> {
    require_permission(&user, Permission::ManageApplicationVersions)?;
    let ver = ApplicationVersion {
        id: format!("appv-{}", Uuid::new_v4()),
        app_name: req.app_name,
        version_name: req.version_name,
        version_code: req.version_code,
        download_url: req.download_url,
        apk_checksum: req.apk_checksum,
        release_notes: req.release_notes,
        target_android_version: req.target_android_version,
        release_channel: req.release_channel,
        deployment_status: "DRAFT".to_string(),
        created_by: user.email,
        created_at: Utc::now(),
    };
    Ok(Json(ApiResponse::ok(
        state.repos.ops.create_app_version(ver).await?,
    )))
}

// Remote Commands
#[derive(Debug, Deserialize)]
pub struct CommandListQuery {
    pub page: Option<u64>,
    pub page_size: Option<u64>,
    pub device_id: Option<String>,
}

pub async fn list_commands(
    State(state): State<AppState>,
    AuthUser(user): AuthUser,
    Query(q): Query<CommandListQuery>,
) -> Result<Json<ApiResponse<PaginatedResponse<RemoteCommand>>>, AppError> {
    require_permission(&user, Permission::ViewDevices)?;
    let pq = PaginationQuery {
        page: q.page,
        page_size: q.page_size,
        search: None,
        sort_by: None,
        sort_dir: None,
    };
    Ok(Json(ApiResponse::ok(
        state.repos.ops.list_commands(&pq, q.device_id).await?,
    )))
}

#[derive(Debug, Deserialize)]
pub struct ExecuteCommandRequest {
    pub command_type: CommandType,
    pub target_device_id: String,
    pub payload: Option<serde_json::Value>,
    pub ttl_seconds: Option<i64>,
}

pub async fn execute_command(
    State(state): State<AppState>,
    AuthUser(user): AuthUser,
    Json(req): Json<ExecuteCommandRequest>,
) -> Result<Json<ApiResponse<RemoteCommand>>, AppError> {
    require_permission(&user, Permission::ExecuteRemoteCommands)?;
    let _dev = state
        .repos
        .devices
        .get_device(&req.target_device_id)
        .await?
        .ok_or_else(|| {
            AppError::NotFound(format!("Device '{}' not found", req.target_device_id))
        })?;

    let now = Utc::now();
    let cmd_id = format!("cmd-{}", Uuid::new_v4());
    let cmd = RemoteCommand {
        id: cmd_id.clone(),
        command_type: req.command_type.clone(),
        target_device_id: req.target_device_id.clone(),
        payload: req.payload.clone().unwrap_or_else(|| serde_json::json!({})),
        requested_by: user.email.clone(),
        status: CommandStatus::Dispatched,
        result_message: Some("Dispatched to Mock Transport (Simulation Mode)".to_string()),
        simulated: true,
        expires_at: now + Duration::seconds(req.ttl_seconds.unwrap_or(60)),
        created_at: now,
        updated_at: now,
    };

    let created = state.repos.ops.create_command(cmd).await?;

    // Publish non-retained one-time command
    let _ = state
        .transport
        .publish(MessageEnvelope {
            correlation_id: cmd_id.clone(),
            device_id: req.target_device_id.clone(),
            topic: MqttTopicBuilder::commands_request(&req.target_device_id),
            qos: 1,
            retained: false,
            payload: serde_json::json!({
                "command_id": cmd_id,
                "command_type": req.command_type,
                "expires_at": created.expires_at
            }),
            timestamp: now,
        })
        .await;

    // Simulate execution result
    let updated = state
        .repos
        .ops
        .update_command_status(
            &cmd_id,
            CommandStatus::Executed,
            Some(format!(
                "Simulated execution of {:?} succeeded",
                req.command_type
            )),
        )
        .await?
        .unwrap_or(created);

    state
        .repos
        .audits
        .record_audit(AuditLog {
            id: Uuid::new_v4().to_string(),
            actor_id: user.id,
            actor_email: user.email,
            actor_role: user.role.as_str().to_string(),
            action: "REMOTE_COMMAND_EXECUTED".to_string(),
            resource_type: "remote_command".to_string(),
            resource_id: updated.id.clone(),
            details: serde_json::json!({
                "command_type": updated.command_type,
                "target_device_id": updated.target_device_id
            }),
            request_id: None,
            simulated: true,
            created_at: Utc::now(),
        })
        .await?;

    Ok(Json(ApiResponse::ok(updated)))
}

// Audit Logs
#[derive(Debug, Deserialize)]
pub struct AuditListQuery {
    pub page: Option<u64>,
    pub page_size: Option<u64>,
    pub search: Option<String>,
    pub resource_type: Option<String>,
    pub actor_email: Option<String>,
}

pub async fn list_audit_logs(
    State(state): State<AppState>,
    AuthUser(user): AuthUser,
    Query(q): Query<AuditListQuery>,
) -> Result<Json<ApiResponse<PaginatedResponse<AuditLog>>>, AppError> {
    require_permission(&user, Permission::ViewAuditLogs)?;
    let pq = PaginationQuery {
        page: q.page,
        page_size: q.page_size,
        search: q.search,
        sort_by: None,
        sort_dir: None,
    };
    Ok(Json(ApiResponse::ok(
        state
            .repos
            .audits
            .list_audit_logs(&pq, q.resource_type, q.actor_email)
            .await?,
    )))
}

// Settings
pub async fn list_settings(
    State(state): State<AppState>,
    AuthUser(user): AuthUser,
) -> Result<Json<ApiResponse<Vec<SystemSetting>>>, AppError> {
    require_permission(&user, Permission::ViewConfiguration)?;
    Ok(Json(ApiResponse::ok(
        state.repos.ops.list_settings().await?,
    )))
}

#[derive(Debug, Deserialize)]
pub struct UpsertSettingRequest {
    pub value: serde_json::Value,
    pub description: Option<String>,
}

pub async fn update_setting(
    State(state): State<AppState>,
    AuthUser(user): AuthUser,
    Path(key): Path<String>,
    Json(req): Json<UpsertSettingRequest>,
) -> Result<Json<ApiResponse<SystemSetting>>, AppError> {
    require_permission(&user, Permission::EditConfiguration)?;
    let setting = SystemSetting {
        key,
        value: req.value,
        description: req.description.unwrap_or_default(),
        updated_by: user.email,
        updated_at: Utc::now(),
    };
    Ok(Json(ApiResponse::ok(
        state.repos.ops.upsert_setting(setting).await?,
    )))
}

// Simulator
#[derive(Debug, Deserialize)]
pub struct GenerateDevicesRequest {
    pub count: usize,
}

pub async fn sim_generate_devices(
    State(state): State<AppState>,
    AuthUser(user): AuthUser,
    Json(req): Json<GenerateDevicesRequest>,
) -> Result<Json<ApiResponse<Vec<Device>>>, AppError> {
    require_permission(&user, Permission::ManageDevices)?;
    let created = generate_virtual_devices(&state, req.count).await?;
    Ok(Json(ApiResponse::ok(created)))
}

#[derive(Debug, Deserialize)]
pub struct SimulateDeviceEventRequest {
    pub device_id: String,
    pub action: SimulationAction,
}

pub async fn sim_trigger_event(
    State(state): State<AppState>,
    AuthUser(user): AuthUser,
    Json(req): Json<SimulateDeviceEventRequest>,
) -> Result<Json<ApiResponse<SimulationResult>>, AppError> {
    require_permission(&user, Permission::ManageDevices)?;
    let res = run_device_simulation(&state, &req.device_id, req.action).await?;
    Ok(Json(ApiResponse::ok(res)))
}

pub async fn sim_get_settings(
    State(state): State<AppState>,
    AuthUser(_user): AuthUser,
) -> Result<Json<ApiResponse<SimulatorSettings>>, AppError> {
    Ok(Json(ApiResponse::ok(
        state.repos.ops.get_simulator_settings().await?,
    )))
}

pub async fn sim_update_settings(
    State(state): State<AppState>,
    AuthUser(user): AuthUser,
    Json(req): Json<SimulatorSettings>,
) -> Result<Json<ApiResponse<SimulatorSettings>>, AppError> {
    require_permission(&user, Permission::ManageDevices)?;
    Ok(Json(ApiResponse::ok(
        state.repos.ops.update_simulator_settings(req).await?,
    )))
}

// MQTT Monitor
#[derive(Debug, Deserialize)]
pub struct MqttLogQuery {
    pub device_id: Option<String>,
    pub topic: Option<String>,
    pub direction: Option<String>,
    pub status: Option<String>,
    pub limit: Option<usize>,
}

#[derive(Debug, Serialize)]
pub struct MqttMonitorResponse {
    pub stats: TransportStats,
    pub messages: Vec<MqttMessageLog>,
    pub monitor_topic: Option<String>,
}

pub async fn get_mqtt_monitor(
    State(state): State<AppState>,
    AuthUser(user): AuthUser,
    Query(q): Query<MqttLogQuery>,
) -> Result<Json<ApiResponse<MqttMonitorResponse>>, AppError> {
    require_permission(&user, Permission::ViewDevices)?;
    let stats = state.transport.stats().await;
    let messages = state
        .transport
        .list_messages(
            q.device_id,
            q.topic,
            q.direction,
            q.status,
            q.limit.unwrap_or(100).min(500),
        )
        .await;
    let monitor_topic = state.transport.monitor_topic().await;
    Ok(Json(ApiResponse::ok(MqttMonitorResponse {
        stats,
        messages,
        monitor_topic,
    })))
}

#[derive(Debug, Deserialize)]
pub struct UpdateMqttMonitorTopicRequest {
    pub topic: String,
}

pub async fn update_mqtt_monitor_topic(
    State(state): State<AppState>,
    AuthUser(user): AuthUser,
    Json(req): Json<UpdateMqttMonitorTopicRequest>,
) -> Result<Json<ApiResponse<serde_json::Value>>, AppError> {
    require_permission(&user, Permission::EditConfiguration)?;
    if state.config.app_mode != AppMode::Connected || !state.config.mqtt_enabled {
        return Err(AppError::ServiceUnavailable(
            "Live MQTT monitor is not enabled".to_string(),
        ));
    }
    let topic = req.topic.trim().to_string();
    if !crate::transport::mqtt_transport::valid_monitor_topic(&topic) {
        return Err(AppError::Validation(
            "Use one exact MQTT topic (1-128 characters, no wildcard or whitespace)".to_string(),
        ));
    }
    let previous = state.transport.monitor_topic().await;
    state.transport.set_monitor_topic(topic.clone()).await?;
    let setting = SystemSetting {
        key: "mqtt.monitor.topic".to_string(),
        value: serde_json::Value::String(topic.clone()),
        description: "Exact topic subscribed by the MQTT diagnostic monitor".to_string(),
        updated_by: user.email,
        updated_at: Utc::now(),
    };
    if let Err(error) = state.repos.ops.upsert_setting(setting).await {
        if let Some(old) = previous {
            let _ = state.transport.set_monitor_topic(old).await;
        }
        return Err(error);
    }
    Ok(Json(ApiResponse::ok(
        serde_json::json!({ "monitor_topic": topic }),
    )))
}

#[derive(Debug, Deserialize)]
pub struct PublishMqttMonitorTestRequest {
    pub message: String,
}

pub async fn publish_mqtt_monitor_test(
    State(state): State<AppState>,
    AuthUser(user): AuthUser,
    Json(req): Json<PublishMqttMonitorTestRequest>,
) -> Result<Json<ApiResponse<serde_json::Value>>, AppError> {
    require_permission(&user, Permission::EditConfiguration)?;
    if state.config.app_mode != AppMode::Connected || !state.config.mqtt_enabled {
        return Err(AppError::ServiceUnavailable(
            "Live MQTT transport is not enabled".to_string(),
        ));
    }
    if state.transport.stats().await.state != TransportConnectionState::Connected {
        return Err(AppError::ServiceUnavailable(
            "MQTT broker is not connected".to_string(),
        ));
    }

    let message = req.message.trim();
    if message.is_empty() || message.len() > 256 || message.chars().any(char::is_control) {
        return Err(AppError::Validation(
            "Message must be 1-256 characters without control characters".to_string(),
        ));
    }
    let topic =
        state.transport.monitor_topic().await.ok_or_else(|| {
            AppError::ServiceUnavailable("MQTT monitor is not active".to_string())
        })?;
    if !topic.starts_with("nodara/test/") {
        return Err(AppError::Validation(
            "Manual publish is limited to topics under nodara/test/".to_string(),
        ));
    }

    let correlation_id = Uuid::new_v4().to_string();
    state
        .transport
        .publish(MessageEnvelope {
            correlation_id: correlation_id.clone(),
            device_id: "manual-test".to_string(),
            topic: topic.clone(),
            qos: 1,
            retained: false,
            payload: serde_json::json!({ "message": message }),
            timestamp: Utc::now(),
        })
        .await?;

    Ok(Json(ApiResponse::ok(serde_json::json!({
        "topic": topic,
        "correlation_id": correlation_id,
        "status": "QUEUED",
    }))))
}

pub async fn clear_mqtt_monitor(
    State(state): State<AppState>,
    AuthUser(user): AuthUser,
) -> Result<Json<ApiResponse<serde_json::Value>>, AppError> {
    require_permission(&user, Permission::ManageDevices)?;
    state.transport.clear_messages().await;
    Ok(Json(ApiResponse::ok(
        serde_json::json!({ "cleared": true }),
    )))
}

// System Health
#[derive(Debug, Serialize)]
pub struct SystemHealthResponse {
    pub status: String,
    pub app_name: String,
    pub app_env: String,
    pub app_mode: String,
    pub database_status: String,
    pub mqtt_status: String,
    pub mqtt_enabled: bool,
    pub mqtt_host: Option<String>,
    pub mqtt_port: u16,
    pub mock_auth_enabled: bool,
    pub timestamp: chrono::DateTime<Utc>,
}

pub async fn system_health(
    State(state): State<AppState>,
) -> Json<ApiResponse<SystemHealthResponse>> {
    let stats = state.transport.stats().await;
    let mode_str = match state.config.app_mode {
        AppMode::Mock => "mock",
        AppMode::Connected => "connected",
    };
    let db_status = match state.config.app_mode {
        AppMode::Mock => "IN_MEMORY_MOCK".to_string(),
        AppMode::Connected => "MYSQL_CONFIGURED".to_string(),
    };
    Json(ApiResponse::ok(SystemHealthResponse {
        status: "HEALTHY".to_string(),
        app_name: state.config.app_name.clone(),
        app_env: state.config.app_env.clone(),
        app_mode: mode_str.to_string(),
        database_status: db_status,
        mqtt_status: format!("{:?}", stats.state),
        mqtt_enabled: state.config.mqtt_enabled,
        mqtt_host: state.config.mqtt_host.clone(),
        mqtt_port: state.config.mqtt_port,
        mock_auth_enabled: state.config.mock_auth_enabled,
        timestamp: Utc::now(),
    }))
}
