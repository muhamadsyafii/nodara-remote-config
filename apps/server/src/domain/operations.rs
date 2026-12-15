use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ApplicationVersion {
    pub id: String,
    pub app_name: String,
    pub version_name: String,
    pub version_code: i64,
    pub download_url: String,
    pub apk_checksum: String,
    pub release_notes: String,
    pub target_android_version: String,
    pub release_channel: String,
    pub deployment_status: String,
    pub created_by: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum CommandType {
    RestartApplication,
    RefreshConfiguration,
    RequestDeviceInfo,
    RequestDiagnosticInfo,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum CommandStatus {
    Pending,
    Dispatched,
    Executed,
    Failed,
    Expired,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct RemoteCommand {
    pub id: String,
    pub command_type: CommandType,
    pub target_device_id: String,
    pub payload: serde_json::Value,
    pub requested_by: String,
    pub status: CommandStatus,
    pub result_message: Option<String>,
    pub simulated: bool,
    pub expires_at: DateTime<Utc>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct AuditLog {
    pub id: String,
    pub actor_id: String,
    pub actor_email: String,
    pub actor_role: String,
    pub action: String,
    pub resource_type: String,
    pub resource_id: String,
    pub details: serde_json::Value,
    pub request_id: Option<String>,
    pub simulated: bool,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct SystemSetting {
    pub key: String,
    pub value: serde_json::Value,
    pub description: String,
    pub updated_by: String,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct SimulatorSettings {
    pub response_delay_ms: u64,
    pub failure_rate: f64,
    pub auto_ack_enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct MqttMessageLog {
    pub id: String,
    pub device_id: String,
    pub topic: String,
    pub direction: String,
    pub qos: u8,
    pub retained: bool,
    pub correlation_id: String,
    pub sanitized_payload: serde_json::Value,
    pub ack_status: String,
    pub simulated: bool,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct OverviewMetrics {
    pub total_devices: u64,
    pub online_devices: u64,
    pub offline_devices: u64,
    pub unknown_devices: u64,
    pub total_device_groups: u64,
    pub active_profiles: u64,
    pub pending_deployments: u64,
    pub applied_configurations: u64,
    pub failed_configurations: u64,
    pub configuration_drift: u64,
    pub connectivity_trend: Vec<TrendPoint>,
    pub deployment_trend: Vec<DeploymentTrendPoint>,
    pub app_version_distribution: Vec<DistributionPoint>,
    pub group_distribution: Vec<DistributionPoint>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct TrendPoint {
    pub label: String,
    pub online: u64,
    pub offline: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct DeploymentTrendPoint {
    pub label: String,
    pub applied: u64,
    pub failed: u64,
    pub pending: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct DistributionPoint {
    pub name: String,
    pub count: u64,
}
