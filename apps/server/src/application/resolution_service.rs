use std::collections::{BTreeMap, HashSet};

use crate::application::secret_crypto::{decrypt, is_encrypted};
use crate::domain::{
    assignment::{
        AssignmentPreview, AssignmentSource, AssignmentTargetType, ConfigAssignment, ConflictItem,
        ConflictingAssignmentDetail, ResolvedParam,
    },
    config::{compute_snapshot_diff, ConfigDefinition, RiskLevel},
    device::{ConnectionStatus, Device},
};
use crate::repositories::Repositories;
use crate::shared::AppError;

fn same_config_value(left: &serde_json::Value, right: &serde_json::Value) -> bool {
    let plain_left = if is_encrypted(left) {
        decrypt(left).ok()
    } else {
        Some(left.clone())
    };
    let plain_right = if is_encrypted(right) {
        decrypt(right).ok()
    } else {
        Some(right.clone())
    };
    matches!((plain_left, plain_right), (Some(a), Some(b)) if a == b)
}

pub fn resolve_device_config(
    device: &Device,
    definitions: &[ConfigDefinition],
    assignments: &[ConfigAssignment],
) -> (Vec<ResolvedParam>, Vec<ConflictItem>) {
    // 1. Start with Application Default
    let mut resolved: BTreeMap<String, ResolvedParam> = BTreeMap::new();
    for def in definitions {
        if !def.is_active || def.is_sensitive {
            continue;
        }
        resolved.insert(
            def.key.clone(),
            ResolvedParam {
                key: def.key.clone(),
                value: def.default_value.clone(),
                source: AssignmentSource::ApplicationDefault,
                source_id: None,
                source_name: "Application Default".to_string(),
                priority: 0,
            },
        );
    }

    // 2. Collect applicable assignments by tier
    // Order: GlobalConfiguration (AllDevices) -> GroupConfiguration (DeviceGroup) -> DeviceOverride (SingleDevice / MultipleDevices)
    let mut global_asgs: Vec<&ConfigAssignment> = Vec::new();
    let mut group_asgs: Vec<&ConfigAssignment> = Vec::new();
    let mut device_asgs: Vec<&ConfigAssignment> = Vec::new();

    for asg in assignments {
        if !asg.is_active {
            continue;
        }
        match asg.target_type {
            AssignmentTargetType::AllDevices => global_asgs.push(asg),
            AssignmentTargetType::DeviceGroup => {
                if asg
                    .target_ids
                    .iter()
                    .any(|gid| device.group_ids.contains(gid))
                {
                    group_asgs.push(asg);
                }
            }
            AssignmentTargetType::SingleDevice | AssignmentTargetType::MultipleDevices => {
                if asg.target_ids.iter().any(|did| did == &device.device_id) {
                    device_asgs.push(asg);
                }
            }
        }
    }

    let mut conflicts = Vec::new();

    // Helper to apply a tier with explicit priority & conflict detection
    let mut apply_tier = |tier_asgs: Vec<&ConfigAssignment>, source: AssignmentSource| {
        // Group by (key, priority) to detect conflicts at the same priority with different values
        let mut by_key: BTreeMap<String, Vec<(&ConfigAssignment, &serde_json::Value)>> =
            BTreeMap::new();
        for asg in tier_asgs {
            for (k, v) in &asg.config_values {
                by_key.entry(k.clone()).or_default().push((asg, v));
            }
        }

        for (key, mut entries) in by_key {
            entries.sort_by(|a, b| b.0.priority.cmp(&a.0.priority));
            if entries.is_empty() {
                continue;
            }
            let top_priority = entries[0].0.priority;
            let top_entries: Vec<_> = entries
                .iter()
                .filter(|(a, _)| a.priority == top_priority)
                .collect();

            if top_entries.len() > 1 {
                let first_val = top_entries[0].1;
                let has_diff = top_entries
                    .iter()
                    .any(|(_, v)| !same_config_value(v, first_val));
                if has_diff {
                    conflicts.push(ConflictItem {
                        device_id: device.device_id.clone(),
                        key: key.clone(),
                        priority: top_priority,
                        conflicting_assignments: top_entries
                            .iter()
                            .map(|(a, v)| ConflictingAssignmentDetail {
                                assignment_id: a.id.clone(),
                                assignment_name: a.name.clone(),
                                value: (*v).clone(),
                            })
                            .collect(),
                    });
                    continue;
                }
            }

            let (winner, val) = entries[0];
            resolved.insert(
                key.clone(),
                ResolvedParam {
                    key,
                    value: val.clone(),
                    source: source.clone(),
                    source_id: Some(winner.id.clone()),
                    source_name: winner.name.clone(),
                    priority: winner.priority,
                },
            );
        }
    };

    apply_tier(global_asgs, AssignmentSource::GlobalAssignment);
    apply_tier(group_asgs, AssignmentSource::GroupAssignment);
    apply_tier(device_asgs, AssignmentSource::DeviceOverride);

    (resolved.into_values().collect(), conflicts)
}

pub async fn resolve_target_devices(
    repos: &Repositories,
    target_type: &AssignmentTargetType,
    target_ids: &[String],
) -> Result<Vec<Device>, AppError> {
    let all = repos.devices.all_devices().await?;
    let selected: Vec<Device> = match target_type {
        AssignmentTargetType::AllDevices => all.into_iter().filter(|d| d.is_active).collect(),
        AssignmentTargetType::SingleDevice => {
            let tid = target_ids.first().ok_or_else(|| {
                AppError::Validation("SingleDevice target requires a device ID".to_string())
            })?;
            all.into_iter()
                .filter(|d| &d.device_id == tid || &d.id == tid)
                .collect()
        }
        AssignmentTargetType::MultipleDevices => {
            let set: HashSet<&String> = target_ids.iter().collect();
            all.into_iter()
                .filter(|d| set.contains(&d.device_id) || set.contains(&d.id))
                .collect()
        }
        AssignmentTargetType::DeviceGroup => {
            let set: HashSet<&String> = target_ids.iter().collect();
            all.into_iter()
                .filter(|d| d.group_ids.iter().any(|gid| set.contains(gid)))
                .collect()
        }
    };
    Ok(selected)
}

pub async fn preview_assignment(
    repos: &Repositories,
    target_type: AssignmentTargetType,
    target_ids: Vec<String>,
    candidate_values: serde_json::Map<String, serde_json::Value>,
    priority: i32,
) -> Result<AssignmentPreview, AppError> {
    let devices = resolve_target_devices(repos, &target_type, &target_ids).await?;
    let definitions = repos.configs.all_active_definitions().await?;
    let mut assignments = repos.assignments.all_active_assignments().await?;

    // Include candidate assignment in simulation
    let candidate = ConfigAssignment {
        id: "candidate-preview".to_string(),
        name: "Candidate Assignment".to_string(),
        description: String::new(),
        target_type: target_type.clone(),
        target_ids: target_ids.clone(),
        profile_id: None,
        config_values: candidate_values.clone(),
        priority,
        is_active: true,
        created_by: "preview".to_string(),
        created_at: chrono::Utc::now(),
        updated_at: chrono::Utc::now(),
    };
    assignments.push(candidate);

    let online_device_count = devices
        .iter()
        .filter(|d| d.connection_status == ConnectionStatus::Online)
        .count() as u64;
    let offline_device_count = devices.len() as u64 - online_device_count;

    let mut all_conflicts = Vec::new();
    let mut unsupported_app_version_devices = Vec::new();

    for dev in &devices {
        let (_, dev_conflicts) = resolve_device_config(dev, &definitions, &assignments);
        all_conflicts.extend(dev_conflicts);

        for def in &definitions {
            if candidate_values.contains_key(&def.key) {
                if let Some(min_v) = def.min_app_version_code {
                    if dev.app_version_code < min_v {
                        unsupported_app_version_devices.push(dev.device_id.clone());
                        break;
                    }
                }
            }
        }
    }

    // Compute sample diff against defaults
    let mut default_map = serde_json::Map::new();
    for def in &definitions {
        if !def.is_sensitive {
            default_map.insert(def.key.clone(), def.default_value.clone());
        }
    }
    let mut merged_sample = default_map.clone();
    for (k, v) in &candidate_values {
        merged_sample.insert(k.clone(), v.clone());
    }
    let changes_sample = compute_snapshot_diff(&default_map, &merged_sample);

    // Risk level calculation
    let mut risk_level = RiskLevel::Low;
    for def in &definitions {
        if candidate_values.contains_key(&def.key) {
            match (&risk_level, &def.risk_level) {
                (_, RiskLevel::Critical) => risk_level = RiskLevel::Critical,
                (RiskLevel::Low | RiskLevel::Medium, RiskLevel::High) => {
                    risk_level = RiskLevel::High
                }
                (RiskLevel::Low, RiskLevel::Medium) => risk_level = RiskLevel::Medium,
                _ => {}
            }
        }
    }

    let can_deploy = all_conflicts.is_empty() && !devices.is_empty();

    Ok(AssignmentPreview {
        target_type,
        target_ids,
        affected_device_count: devices.len() as u64,
        affected_device_ids: devices.iter().map(|d| d.device_id.clone()).collect(),
        online_device_count,
        offline_device_count,
        changes_sample,
        conflicts: all_conflicts,
        unsupported_app_version_devices,
        risk_level,
        can_deploy,
    })
}
