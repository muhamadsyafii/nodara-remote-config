use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::assignment::AssignmentTargetType;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum PerDeviceStatus {
    Pending,
    Dispatched,
    Received,
    Applying,
    Applied,
    Failed,
    Deferred,
    TimedOut,
    Superseded,
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum AggregateDeploymentStatus {
    Draft,
    Scheduled,
    InProgress,
    Completed,
    PartiallyCompleted,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Deployment {
    pub id: String,
    pub idempotency_key: String,
    pub revision_id: String,
    pub version_number: i64,
    pub target_type: AssignmentTargetType,
    pub target_ids: Vec<String>,
    pub target_snapshot_device_ids: Vec<String>,
    pub status: AggregateDeploymentStatus,
    pub change_reason: String,
    pub total_targets: u64,
    pub applied_count: u64,
    pub failed_count: u64,
    pub pending_count: u64,
    pub created_by: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct DeploymentTarget {
    pub id: String,
    pub deployment_id: String,
    pub device_id: String,
    pub status: PerDeviceStatus,
    pub correlation_id: String,
    pub attempts: i32,
    pub last_error: Option<String>,
    pub dispatched_at: Option<DateTime<Utc>>,
    pub acked_at: Option<DateTime<Utc>>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct DeploymentEvent {
    pub id: String,
    pub deployment_id: String,
    pub device_id: String,
    pub status: PerDeviceStatus,
    pub correlation_id: String,
    pub message: String,
    pub simulated: bool,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OutboxEvent {
    pub id: String,
    pub event_type: String,
    pub aggregate_id: String,
    pub payload: serde_json::Value,
    pub correlation_id: String,
    pub status: OutboxStatus,
    pub retry_count: i32,
    pub max_retries: i32,
    pub next_retry_at: DateTime<Utc>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum OutboxStatus {
    Pending,
    Processing,
    Processed,
    Failed,
}
