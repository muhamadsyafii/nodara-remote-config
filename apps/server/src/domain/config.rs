use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ConfigDataType {
    Boolean,
    Integer,
    Decimal,
    String,
    JsonObject,
    JsonArray,
    Url,
    Enum,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum RiskLevel {
    Low,
    Medium,
    High,
    Critical,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ConfigDefinition {
    pub id: String,
    pub key: String,
    pub display_name: String,
    pub description: String,
    pub category: String,
    pub data_type: ConfigDataType,
    pub default_value: serde_json::Value,
    pub validation_rules: serde_json::Value,
    pub is_required: bool,
    pub is_sensitive: bool,
    pub requires_restart: bool,
    pub risk_level: RiskLevel,
    pub min_app_version_code: Option<i64>,
    pub is_active: bool,
    pub version: i64,
    pub created_by: String,
    pub updated_by: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ProfileStatus {
    Draft,
    Published,
    Archived,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ConfigProfile {
    pub id: String,
    pub name: String,
    pub description: String,
    pub status: ProfileStatus,
    pub current_revision: i64,
    pub values: serde_json::Map<String, serde_json::Value>,
    pub created_by: String,
    pub updated_by: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ConfigRevision {
    pub id: String,
    pub profile_id: Option<String>,
    pub version_number: i64,
    pub snapshot: serde_json::Value,
    pub previous_revision_id: Option<String>,
    pub changed_parameters: Vec<DiffEntry>,
    pub created_by: String,
    pub change_reason: String,
    pub deployment_target_summary: Option<String>,
    pub checksum: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum DiffKind {
    Added,
    Modified,
    Removed,
    Unchanged,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct DiffEntry {
    pub key: String,
    pub kind: DiffKind,
    pub old_value: Option<serde_json::Value>,
    pub new_value: Option<serde_json::Value>,
}

pub fn compute_snapshot_diff(
    old_map: &serde_json::Map<String, serde_json::Value>,
    new_map: &serde_json::Map<String, serde_json::Value>,
) -> Vec<DiffEntry> {
    let mut keys = std::collections::BTreeSet::new();
    for k in old_map.keys() {
        keys.insert(k.clone());
    }
    for k in new_map.keys() {
        keys.insert(k.clone());
    }

    keys.into_iter()
        .map(|key| match (old_map.get(&key), new_map.get(&key)) {
            (None, Some(new_v)) => DiffEntry {
                key,
                kind: DiffKind::Added,
                old_value: None,
                new_value: Some(new_v.clone()),
            },
            (Some(old_v), None) => DiffEntry {
                key,
                kind: DiffKind::Removed,
                old_value: Some(old_v.clone()),
                new_value: None,
            },
            (Some(old_v), Some(new_v)) if old_v != new_v => DiffEntry {
                key,
                kind: DiffKind::Modified,
                old_value: Some(old_v.clone()),
                new_value: Some(new_v.clone()),
            },
            (Some(old_v), Some(new_v)) => DiffEntry {
                key,
                kind: DiffKind::Unchanged,
                old_value: Some(old_v.clone()),
                new_value: Some(new_v.clone()),
            },
            (None, None) => unreachable!(),
        })
        .collect()
}
