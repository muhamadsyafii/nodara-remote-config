use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ConnectionStatus {
    Online,
    Offline,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SyncStatus {
    InSync,
    OutOfSync,
    Pending,
    Applying,
    Failed,
    Unknown,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Device {
    pub id: String,
    pub device_id: String,
    pub name: String,
    pub model: String,
    pub manufacturer: String,
    pub android_version: String,
    pub app_version: String,
    pub app_version_code: i64,
    pub location: String,
    pub ip_address: Option<String>,
    pub tags: Vec<String>,
    pub group_ids: Vec<String>,
    pub connection_status: ConnectionStatus,
    pub sync_status: SyncStatus,
    pub desired_version: i64,
    pub reported_version: i64,
    pub last_seen_at: Option<DateTime<Utc>>,
    pub last_config_sync_at: Option<DateTime<Utc>>,
    pub is_active: bool,
    pub is_simulated: bool,
    pub registered_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum GroupType {
    Customer,
    Company,
    Location,
    Region,
    DeviceModel,
    ApplicationVersion,
    Environment,
    Custom,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct DeviceGroup {
    pub id: String,
    pub name: String,
    pub description: String,
    pub group_type: GroupType,
    pub member_device_ids: Vec<String>,
    pub created_by: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct DeviceConfigDesired {
    pub device_id: String,
    pub revision_id: String,
    pub version_number: i64,
    pub config_snapshot: serde_json::Value,
    pub checksum: String,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct DeviceConfigReported {
    pub device_id: String,
    pub version_number: i64,
    pub config_snapshot: serde_json::Value,
    pub checksum: String,
    pub status: SyncStatus,
    pub last_error: Option<String>,
    pub reported_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct DeviceActivityEntry {
    pub id: String,
    pub device_id: String,
    pub event_type: String,
    pub message: String,
    pub simulated: bool,
    pub created_at: DateTime<Utc>,
}
