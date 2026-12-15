use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::config::{DiffEntry, RiskLevel};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum AssignmentTargetType {
    SingleDevice,
    MultipleDevices,
    DeviceGroup,
    AllDevices,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum AssignmentSource {
    ApplicationDefault,
    GlobalAssignment,
    GroupAssignment,
    DeviceOverride,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ConfigAssignment {
    pub id: String,
    pub name: String,
    pub description: String,
    pub target_type: AssignmentTargetType,
    pub target_ids: Vec<String>,
    pub profile_id: Option<String>,
    pub config_values: serde_json::Map<String, serde_json::Value>,
    pub priority: i32,
    pub is_active: bool,
    pub created_by: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ResolvedParam {
    pub key: String,
    pub value: serde_json::Value,
    pub source: AssignmentSource,
    pub source_id: Option<String>,
    pub source_name: String,
    pub priority: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ConflictItem {
    pub device_id: String,
    pub key: String,
    pub priority: i32,
    pub conflicting_assignments: Vec<ConflictingAssignmentDetail>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ConflictingAssignmentDetail {
    pub assignment_id: String,
    pub assignment_name: String,
    pub value: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct AssignmentPreview {
    pub target_type: AssignmentTargetType,
    pub target_ids: Vec<String>,
    pub affected_device_count: u64,
    pub affected_device_ids: Vec<String>,
    pub online_device_count: u64,
    pub offline_device_count: u64,
    pub changes_sample: Vec<DiffEntry>,
    pub conflicts: Vec<ConflictItem>,
    pub unsupported_app_version_devices: Vec<String>,
    pub risk_level: RiskLevel,
    pub can_deploy: bool,
}
