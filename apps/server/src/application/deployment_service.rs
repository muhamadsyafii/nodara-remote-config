use chrono::Utc;
use uuid::Uuid;

use crate::application::{
    resolution_service::{preview_assignment, resolve_device_config, resolve_target_devices},
    secret_crypto::{prepare_input, reveal_snapshot},
    AppState,
};
use crate::config::AppMode;
use crate::domain::{
    assignment::AssignmentTargetType,
    config::{compute_snapshot_diff, ConfigRevision},
    deployment::{
        AggregateDeploymentStatus, Deployment, DeploymentEvent, DeploymentTarget, OutboxEvent,
        OutboxStatus, PerDeviceStatus,
    },
    device::{
        ConnectionStatus, DeviceActivityEntry, DeviceConfigDesired, DeviceConfigReported,
        SyncStatus,
    },
    operations::AuditLog,
};
use crate::shared::{compute_sha256_json, AppError};
use crate::transport::{MessageEnvelope, MqttTopicBuilder};

pub struct CreateDeploymentInput {
    pub idempotency_key: String,
    pub target_type: AssignmentTargetType,
    pub target_ids: Vec<String>,
    pub profile_id: Option<String>,
    pub config_values: serde_json::Map<String, serde_json::Value>,
    pub change_reason: String,
    pub actor_id: String,
    pub actor_email: String,
    pub actor_role: String,
}

pub async fn create_and_dispatch_deployment(
    state: &AppState,
    input: CreateDeploymentInput,
) -> Result<Deployment, AppError> {
    if let Some(existing) = state
        .repos
        .deployments
        .find_by_idempotency_key(&input.idempotency_key)
        .await?
    {
        return Ok(existing);
    }

    let definitions = state.repos.configs.all_active_definitions().await?;
    let mut prepared_values = input.config_values.clone();
    prepare_input(&mut prepared_values, &definitions)?;

    let preview = preview_assignment(
        &state.repos,
        input.target_type.clone(),
        input.target_ids.clone(),
        prepared_values.clone(),
        100,
    )
    .await?;

    if !preview.conflicts.is_empty() {
        return Err(AppError::Conflict(format!(
            "Deployment blocked: {} unresolved configuration conflict(s) detected.",
            preview.conflicts.len()
        )));
    }

    let target_devices =
        resolve_target_devices(&state.repos, &input.target_type, &input.target_ids).await?;
    let assignments = state.repos.assignments.all_active_assignments().await?;
    if target_devices.is_empty() {
        return Err(AppError::Validation(
            "No target devices matched the selected assignment target.".to_string(),
        ));
    }

    // Revisions and desired snapshots contain ciphertext for sensitive fields.
    let mut snapshot_map = serde_json::Map::new();
    for def in &definitions {
        if !def.is_sensitive {
            snapshot_map.insert(def.key.clone(), def.default_value.clone());
        }
    }
    for (k, v) in &prepared_values {
        snapshot_map.insert(k.clone(), v.clone());
    }

    let version_number = state.repos.profiles.next_revision_number().await?;
    let snapshot_val = serde_json::Value::Object(snapshot_map.clone());
    let checksum = compute_sha256_json(&reveal_snapshot(&snapshot_val, &definitions)?);
    let now = Utc::now();

    let revision = ConfigRevision {
        id: format!("rev-{:04}", version_number),
        profile_id: input.profile_id.clone(),
        version_number,
        snapshot: snapshot_val.clone(),
        previous_revision_id: None,
        changed_parameters: compute_snapshot_diff(&serde_json::Map::new(), &snapshot_map),
        created_by: input.actor_email.clone(),
        change_reason: input.change_reason.clone(),
        deployment_target_summary: Some(format!(
            "{:?} ({} devices)",
            input.target_type,
            target_devices.len()
        )),
        checksum: checksum.clone(),
        created_at: now,
    };
    state
        .repos
        .profiles
        .create_revision(revision.clone())
        .await?;

    let deployment_id = format!("dep-{}", Uuid::new_v4());
    let mut targets = Vec::with_capacity(target_devices.len());
    let mut outbox = Vec::with_capacity(target_devices.len());
    let mut snapshot_device_ids = Vec::with_capacity(target_devices.len());

    for mut dev in target_devices {
        let (resolved, conflicts) = resolve_device_config(&dev, &definitions, &assignments);
        if !conflicts.is_empty() {
            return Err(AppError::Conflict(format!(
                "Device '{}' has conflicting assignments",
                dev.device_id
            )));
        }
        let mut device_map = serde_json::Map::new();
        for param in resolved {
            device_map.insert(param.key, param.value);
        }
        for (key, value) in &prepared_values {
            device_map.insert(key.clone(), value.clone());
        }
        let device_snapshot = serde_json::Value::Object(device_map);
        let device_checksum =
            compute_sha256_json(&reveal_snapshot(&device_snapshot, &definitions)?);
        snapshot_device_ids.push(dev.device_id.clone());
        state
            .repos
            .deployments
            .mark_previous_targets_superseded(&dev.device_id, &deployment_id)
            .await?;

        state
            .repos
            .devices
            .upsert_desired_config(DeviceConfigDesired {
                device_id: dev.device_id.clone(),
                revision_id: revision.id.clone(),
                version_number,
                config_snapshot: device_snapshot,
                checksum: device_checksum.clone(),
                updated_at: now,
            })
            .await?;

        dev.desired_version = version_number;
        dev.sync_status = if dev.connection_status == ConnectionStatus::Offline {
            SyncStatus::Pending
        } else {
            SyncStatus::Pending
        };
        dev.updated_at = now;
        state.repos.devices.update_device(dev.clone()).await?;

        let correlation_id = Uuid::new_v4().to_string();
        let initial_status = if dev.connection_status == ConnectionStatus::Offline {
            PerDeviceStatus::Deferred
        } else {
            PerDeviceStatus::Pending
        };

        targets.push(DeploymentTarget {
            id: Uuid::new_v4().to_string(),
            deployment_id: deployment_id.clone(),
            device_id: dev.device_id.clone(),
            status: initial_status,
            correlation_id: correlation_id.clone(),
            attempts: 0,
            last_error: None,
            dispatched_at: None,
            acked_at: None,
            updated_at: now,
        });

        outbox.push(OutboxEvent {
            id: Uuid::new_v4().to_string(),
            event_type: "CONFIG_DESIRED_NOTIFICATION".to_string(),
            aggregate_id: deployment_id.clone(),
            payload: serde_json::json!({
                "deployment_id": deployment_id,
                "device_id": dev.device_id,
                "revision_id": revision.id,
                "version_number": version_number,
                "checksum": device_checksum,
                "correlation_id": correlation_id,
            }),
            correlation_id,
            status: OutboxStatus::Pending,
            retry_count: 0,
            max_retries: 5,
            next_retry_at: now,
            created_at: now,
        });
    }

    let total_targets = targets.len() as u64;
    let deployment = Deployment {
        id: deployment_id.clone(),
        idempotency_key: input.idempotency_key,
        revision_id: revision.id.clone(),
        version_number,
        target_type: input.target_type,
        target_ids: input.target_ids,
        target_snapshot_device_ids: snapshot_device_ids,
        status: AggregateDeploymentStatus::InProgress,
        change_reason: input.change_reason,
        total_targets,
        applied_count: 0,
        failed_count: 0,
        pending_count: total_targets,
        created_by: input.actor_email.clone(),
        created_at: now,
        updated_at: now,
    };

    let created = state
        .repos
        .deployments
        .create_deployment(deployment, targets, outbox)
        .await?;

    state
        .repos
        .audits
        .record_audit(AuditLog {
            id: Uuid::new_v4().to_string(),
            actor_id: input.actor_id,
            actor_email: input.actor_email,
            actor_role: input.actor_role,
            action: "DEPLOYMENT_CREATED".to_string(),
            resource_type: "deployment".to_string(),
            resource_id: created.id.clone(),
            details: serde_json::json!({
                "revision_id": revision.id,
                "version_number": version_number,
                "total_targets": total_targets
            }),
            request_id: None,
            simulated: false,
            created_at: now,
        })
        .await?;

    // Process outbox immediately for responsive Mock Mode & Connected Mode
    process_outbox_batch(state).await?;

    state.emit_sse(
        "deployment.created",
        None,
        true,
        serde_json::json!({ "deployment_id": created.id, "version_number": version_number }),
    );

    Ok(created)
}

pub async fn process_outbox_batch(state: &AppState) -> Result<usize, AppError> {
    let pending = state.repos.deployments.list_pending_outbox(100).await?;
    let mut processed_count = 0;

    for mut evt in pending {
        let device_id = evt
            .payload
            .get("device_id")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();

        let Some(desired) = state.repos.devices.get_desired_config(&device_id).await? else {
            evt.status = OutboxStatus::Failed;
            state.repos.deployments.update_outbox_event(evt).await?;
            continue;
        };
        if desired.version_number != evt.payload["version_number"].as_i64().unwrap_or(-1) {
            // A newer revision replaced this event. Never overwrite the retained
            // MQTT message with an obsolete configuration.
            evt.status = OutboxStatus::Processed;
            state.repos.deployments.update_outbox_event(evt).await?;
            continue;
        }
        let mut payload = evt.payload.clone();
        if state.config.mqtt_tls_enabled || state.config.mqtt_allow_insecure_dev_config {
            let definitions = state.repos.configs.all_active_definitions().await?;
            let plain = reveal_snapshot(&desired.config_snapshot, &definitions)?;
            if compute_sha256_json(&plain) != desired.checksum {
                return Err(AppError::Conflict(
                    "Desired config checksum changed before MQTT publish".into(),
                ));
            }
            // Android verifies these exact UTF-8 bytes. Re-serializing an object on
            // another platform can change key order or number formatting.
            payload["config_json"] = serde_json::Value::String(
                serde_json::to_string(&plain).map_err(|e| AppError::Internal(e.to_string()))?,
            );
            payload["config"] = plain;
        }
        let envelope = MessageEnvelope {
            correlation_id: evt.correlation_id.clone(),
            device_id: device_id.clone(),
            topic: MqttTopicBuilder::config_desired(&device_id),
            qos: 1,
            retained: true,
            payload,
            timestamp: Utc::now(),
        };

        match state.transport.publish(envelope).await {
            Ok(()) => {
                evt.status = OutboxStatus::Processed;
                state
                    .repos
                    .deployments
                    .update_outbox_event(evt.clone())
                    .await?;

                if let Some(mut target) = state
                    .repos
                    .deployments
                    .get_target_by_correlation(&evt.correlation_id)
                    .await?
                {
                    if target.status == PerDeviceStatus::Pending {
                        target.status = PerDeviceStatus::Dispatched;
                        target.attempts += 1;
                        target.dispatched_at = Some(Utc::now());
                        target.updated_at = Utc::now();
                        state
                            .repos
                            .deployments
                            .update_deployment_target(target.clone())
                            .await?;

                        state
                            .repos
                            .deployments
                            .add_deployment_event(DeploymentEvent {
                                id: Uuid::new_v4().to_string(),
                                deployment_id: target.deployment_id.clone(),
                                device_id: target.device_id.clone(),
                                status: PerDeviceStatus::Dispatched,
                                correlation_id: target.correlation_id.clone(),
                                message: if state.config.mqtt_tls_enabled
                                    || state.config.mqtt_allow_insecure_dev_config
                                {
                                    "Desired JSON configuration queued to MQTT transport"
                                        .to_string()
                                } else {
                                    "Desired revision metadata queued to MQTT transport".to_string()
                                },
                                simulated: state.config.app_mode == AppMode::Mock,
                                created_at: Utc::now(),
                            })
                            .await?;
                    }
                }
                processed_count += 1;
            }
            Err(e) => {
                evt.retry_count += 1;
                if evt.retry_count >= evt.max_retries {
                    evt.status = OutboxStatus::Failed;
                } else {
                    evt.next_retry_at =
                        Utc::now() + chrono::Duration::seconds(5 * evt.retry_count as i64);
                }
                tracing::warn!(error = %e, outbox_id = %evt.id, "Outbox publish failed; scheduled retry");
                state.repos.deployments.update_outbox_event(evt).await?;
            }
        }
    }

    Ok(processed_count)
}

pub struct AckInput {
    pub device_id: String,
    pub correlation_id: String,
    pub version_number: i64,
    pub status: PerDeviceStatus,
    pub checksum: String,
    pub error_message: Option<String>,
    pub simulated: bool,
}

pub async fn process_device_ack(state: &AppState, input: AckInput) -> Result<(), AppError> {
    let target = state
        .repos
        .deployments
        .get_target_by_correlation(&input.correlation_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Unknown deployment correlation ID".to_string()))?;
    if target.device_id != input.device_id {
        return Err(AppError::Forbidden(
            "ACK belongs to another device".to_string(),
        ));
    }
    let deployment = state
        .repos
        .deployments
        .get_deployment(&target.deployment_id)
        .await?
        .ok_or_else(|| AppError::NotFound("ACK deployment not found".to_string()))?;
    if input.version_number != deployment.version_number {
        return Err(AppError::Validation(
            "ACK version does not match deployment".to_string(),
        ));
    }
    if matches!(
        target.status,
        PerDeviceStatus::Superseded | PerDeviceStatus::Cancelled
    ) {
        return Ok(());
    }
    let mut device = state
        .repos
        .devices
        .get_device(&input.device_id)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("Device '{}' not found", input.device_id)))?;

    // Monotonic version guard: older acknowledgment must never overwrite newer reported state
    if input.version_number < device.reported_version {
        state
            .repos
            .devices
            .add_device_activity(DeviceActivityEntry {
                id: Uuid::new_v4().to_string(),
                device_id: device.device_id.clone(),
                event_type: "STALE_ACK_IGNORED".to_string(),
                message: format!(
                    "Ignored stale acknowledgment for v{} (current reported is v{})",
                    input.version_number, device.reported_version
                ),
                simulated: input.simulated,
                created_at: Utc::now(),
            })
            .await?;
        return Ok(());
    }

    let now = Utc::now();
    let desired = state
        .repos
        .devices
        .get_desired_config(&device.device_id)
        .await?;
    let mut effective_status = input.status.clone();
    let mut err_msg = input.error_message.clone();

    if input.version_number < device.desired_version {
        return Ok(());
    }
    if effective_status == PerDeviceStatus::Applied {
        match desired.as_ref() {
            Some(d) if d.version_number == input.version_number => {
                if d.checksum != input.checksum {
                    effective_status = PerDeviceStatus::Failed;
                    err_msg = Some(format!(
                        "Checksum mismatch: expected {}, got {}",
                        d.checksum, input.checksum
                    ));
                }
            }
            _ => {
                return Err(AppError::Validation(
                    "ACK has no matching desired configuration".to_string(),
                ));
            }
        }
    }

    if let Some(mut target) = state
        .repos
        .deployments
        .get_target_by_correlation(&input.correlation_id)
        .await?
    {
        // Idempotent duplicate ack check
        if target.status == PerDeviceStatus::Applied {
            return Ok(());
        }
        target.status = effective_status.clone();
        target.last_error = err_msg.clone();
        if matches!(
            effective_status,
            PerDeviceStatus::Applied | PerDeviceStatus::Failed
        ) {
            target.acked_at = Some(now);
        }
        target.updated_at = now;
        state
            .repos
            .deployments
            .update_deployment_target(target.clone())
            .await?;

        state
            .repos
            .deployments
            .add_deployment_event(DeploymentEvent {
                id: Uuid::new_v4().to_string(),
                deployment_id: target.deployment_id.clone(),
                device_id: device.device_id.clone(),
                status: effective_status.clone(),
                correlation_id: input.correlation_id.clone(),
                message: err_msg
                    .clone()
                    .unwrap_or_else(|| format!("Device reported {:?}", effective_status)),
                simulated: input.simulated,
                created_at: now,
            })
            .await?;

        state
            .repos
            .deployments
            .recalculate_deployment_counts(&target.deployment_id)
            .await?;
    }

    let sync_status = match effective_status {
        PerDeviceStatus::Applied => {
            device.reported_version = input.version_number;
            device.last_config_sync_at = Some(now);
            if device.reported_version == device.desired_version {
                SyncStatus::InSync
            } else {
                SyncStatus::OutOfSync
            }
        }
        PerDeviceStatus::Applying => SyncStatus::Applying,
        PerDeviceStatus::Failed | PerDeviceStatus::TimedOut => SyncStatus::Failed,
        _ => SyncStatus::Pending,
    };

    device.sync_status = sync_status.clone();
    device.last_seen_at = Some(now);
    device.updated_at = now;
    state.repos.devices.update_device(device.clone()).await?;

    if effective_status == PerDeviceStatus::Applied {
        let snap = desired
            .map(|d| d.config_snapshot)
            .unwrap_or_else(|| serde_json::json!({}));
        state
            .repos
            .devices
            .upsert_reported_config(DeviceConfigReported {
                device_id: device.device_id.clone(),
                version_number: device.reported_version,
                config_snapshot: snap,
                checksum: input.checksum.clone(),
                status: sync_status,
                last_error: err_msg.clone(),
                reported_at: now,
            })
            .await?;
    }

    state
        .transport
        .record_incoming(
            &device.device_id,
            MqttTopicBuilder::config_ack(&device.device_id),
            serde_json::json!({
                "version_number": input.version_number,
                "status": effective_status,
                "checksum": input.checksum,
                "error": err_msg
            }),
            input.correlation_id.clone(),
            format!("{:?}", effective_status).to_uppercase(),
        )
        .await?;

    state
        .repos
        .devices
        .add_device_activity(DeviceActivityEntry {
            id: Uuid::new_v4().to_string(),
            device_id: device.device_id.clone(),
            event_type: format!("CONFIG_{:?}", effective_status).to_uppercase(),
            message: err_msg.unwrap_or_else(|| {
                format!(
                    "Configuration v{} status: {:?}",
                    input.version_number, effective_status
                )
            }),
            simulated: input.simulated,
            created_at: now,
        })
        .await?;

    state.emit_sse(
        "device.ack",
        Some(input.correlation_id),
        input.simulated,
        serde_json::json!({
            "device_id": device.device_id,
            "version_number": input.version_number,
            "status": effective_status
        }),
    );

    Ok(())
}

pub async fn rollback_to_revision(
    state: &AppState,
    revision_id: &str,
    target_type: AssignmentTargetType,
    target_ids: Vec<String>,
    reason: String,
    actor_id: String,
    actor_email: String,
    actor_role: String,
) -> Result<Deployment, AppError> {
    let rev = state
        .repos
        .profiles
        .get_revision(revision_id)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("Revision '{}' not found", revision_id)))?;

    let map =
        rev.snapshot.as_object().cloned().ok_or_else(|| {
            AppError::Internal("Revision snapshot is not a JSON object".to_string())
        })?;

    create_and_dispatch_deployment(
        state,
        CreateDeploymentInput {
            idempotency_key: format!("rollback-{}-{}", revision_id, Uuid::new_v4()),
            target_type,
            target_ids,
            profile_id: rev.profile_id,
            config_values: map,
            change_reason: format!("Rollback to v{}: {}", rev.version_number, reason),
            actor_id,
            actor_email,
            actor_role,
        },
    )
    .await
}
