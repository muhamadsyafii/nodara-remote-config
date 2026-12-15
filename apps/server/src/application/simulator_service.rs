use chrono::Utc;
use rand::Rng;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::application::{
    deployment_service::{process_device_ack, AckInput},
    AppState,
};
use crate::domain::{
    deployment::PerDeviceStatus,
    device::{ConnectionStatus, Device, DeviceActivityEntry, SyncStatus},
};
use crate::shared::AppError;
use crate::transport::MqttTopicBuilder;

#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SimulationAction {
    Online,
    Offline,
    Reconnect,
    ConfigReceived,
    ConfigApplied,
    ConfigFailed,
    DelayedAck,
    DuplicateAck,
    OutdatedConfig,
    IncompatibleAppVersion,
    NetworkInterruption,
    DeviceRestart,
    ChecksumMismatch,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct SimulationResult {
    pub device_id: String,
    pub action: String,
    pub message: String,
    pub simulated: bool,
}

pub async fn generate_virtual_devices(
    state: &AppState,
    count: usize,
) -> Result<Vec<Device>, AppError> {
    if !(1..=1000).contains(&count) {
        return Err(AppError::Validation(
            "Virtual device generation count must be between 1 and 1000".to_string(),
        ));
    }

    let existing = state.repos.devices.all_devices().await?;
    let start_idx = existing.len() + 1;
    let now = Utc::now();
    let models = [
        "DS-4K-Pro",
        "AndroidBox-X2",
        "Pixel-Tablet-Sim",
        "Kiosk-Panel-10",
    ];
    let locations = ["Jakarta", "Surabaya", "Bandung", "Medan", "Denpasar"];

    let mut batch = Vec::with_capacity(count);
    for i in 0..count {
        let num = start_idx + i;
        let dev_id = format!("sim-device-{:04}", num);
        let model = models[i % models.len()];
        let loc = locations[i % locations.len()];
        let online = i % 5 != 0; // 80% online

        batch.push(Device {
            id: format!("dev-sim-{}", Uuid::new_v4()),
            device_id: dev_id.clone(),
            name: format!("Simulated Display {:04}", num),
            model: model.to_string(),
            manufacturer: "VirtualSim".to_string(),
            android_version: if i % 2 == 0 {
                "13".to_string()
            } else {
                "12".to_string()
            },
            app_version: "1.4.7".to_string(),
            app_version_code: 6,
            location: loc.to_string(),
            ip_address: Some(format!("10.99.{}.{}", (num / 250) % 255, num % 250 + 1)),
            tags: vec!["simulated".to_string(), "virtual-fleet".to_string()],
            group_ids: vec![],
            connection_status: if online {
                ConnectionStatus::Online
            } else {
                ConnectionStatus::Offline
            },
            sync_status: SyncStatus::InSync,
            desired_version: 1,
            reported_version: 1,
            last_seen_at: if online { Some(now) } else { None },
            last_config_sync_at: Some(now),
            is_active: true,
            is_simulated: true,
            registered_at: now,
            updated_at: now,
        });
    }

    let created = state.repos.devices.create_devices_batch(batch).await?;
    state.emit_sse(
        "simulator.devices_generated",
        None,
        true,
        serde_json::json!({ "count": created.len() }),
    );
    Ok(created)
}

pub async fn run_device_simulation(
    state: &AppState,
    device_id: &str,
    action: SimulationAction,
) -> Result<SimulationResult, AppError> {
    let mut device = state
        .repos
        .devices
        .get_device(device_id)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("Device '{}' not found", device_id)))?;

    let sim_settings = state.repos.ops.get_simulator_settings().await?;
    if sim_settings.response_delay_ms > 0 {
        let capped = sim_settings.response_delay_ms.min(2000);
        tokio::time::sleep(std::time::Duration::from_millis(capped)).await;
    }

    let now = Utc::now();
    let targets = state
        .repos
        .deployments
        .list_targets_for_device(&device.device_id)
        .await?;
    let latest_corr = targets
        .first()
        .map(|t| t.correlation_id.clone())
        .unwrap_or_else(|| Uuid::new_v4().to_string());
    let desired = state
        .repos
        .devices
        .get_desired_config(&device.device_id)
        .await?;
    let desired_ver = desired
        .as_ref()
        .map(|d| d.version_number)
        .unwrap_or(device.desired_version);
    let desired_checksum = desired
        .as_ref()
        .map(|d| d.checksum.clone())
        .unwrap_or_else(|| "mock-checksum".to_string());

    let msg = match action {
        SimulationAction::Online => {
            device.connection_status = ConnectionStatus::Online;
            device.last_seen_at = Some(now);
            device.updated_at = now;
            state.repos.devices.update_device(device.clone()).await?;
            "Device transitioned to ONLINE".to_string()
        }
        SimulationAction::Offline => {
            device.connection_status = ConnectionStatus::Offline;
            device.updated_at = now;
            state.repos.devices.update_device(device.clone()).await?;
            "Device transitioned to OFFLINE".to_string()
        }
        SimulationAction::Reconnect => {
            device.connection_status = ConnectionStatus::Online;
            device.last_seen_at = Some(now);
            device.updated_at = now;
            state.repos.devices.update_device(device.clone()).await?;

            // On reconnect, fetch and apply latest desired config if behind
            if device.desired_version > device.reported_version {
                process_device_ack(
                    state,
                    AckInput {
                        device_id: device.device_id.clone(),
                        correlation_id: latest_corr.clone(),
                        version_number: desired_ver,
                        status: PerDeviceStatus::Applied,
                        checksum: desired_checksum.clone(),
                        error_message: None,
                        simulated: true,
                    },
                )
                .await?;
                format!(
                    "Device reconnected and synced desired config v{}",
                    desired_ver
                )
            } else {
                "Device reconnected (already in sync)".to_string()
            }
        }
        SimulationAction::ConfigReceived => {
            process_device_ack(
                state,
                AckInput {
                    device_id: device.device_id.clone(),
                    correlation_id: latest_corr.clone(),
                    version_number: desired_ver,
                    status: PerDeviceStatus::Received,
                    checksum: desired_checksum.clone(),
                    error_message: None,
                    simulated: true,
                },
            )
            .await?;
            format!("Simulated CONFIG_RECEIVED for v{}", desired_ver)
        }
        SimulationAction::ConfigApplied => {
            let random_fail = {
                let mut rng = rand::thread_rng();
                rng.gen::<f64>() < sim_settings.failure_rate
            };
            let status = if random_fail {
                PerDeviceStatus::Failed
            } else {
                PerDeviceStatus::Applied
            };
            process_device_ack(
                state,
                AckInput {
                    device_id: device.device_id.clone(),
                    correlation_id: latest_corr.clone(),
                    version_number: desired_ver,
                    status: status.clone(),
                    checksum: desired_checksum.clone(),
                    error_message: if random_fail {
                        Some("Simulated probabilistic failure rate triggered".to_string())
                    } else {
                        None
                    },
                    simulated: true,
                },
            )
            .await?;
            format!("Simulated {:?} for v{}", status, desired_ver)
        }
        SimulationAction::ConfigFailed => {
            process_device_ack(
                state,
                AckInput {
                    device_id: device.device_id.clone(),
                    correlation_id: latest_corr.clone(),
                    version_number: desired_ver,
                    status: PerDeviceStatus::Failed,
                    checksum: desired_checksum.clone(),
                    error_message: Some("Simulated device configuration apply failure".to_string()),
                    simulated: true,
                },
            )
            .await?;
            format!("Simulated CONFIG_FAILED for v{}", desired_ver)
        }
        SimulationAction::DelayedAck => {
            tokio::time::sleep(std::time::Duration::from_millis(400)).await;
            process_device_ack(
                state,
                AckInput {
                    device_id: device.device_id.clone(),
                    correlation_id: latest_corr.clone(),
                    version_number: desired_ver,
                    status: PerDeviceStatus::Applied,
                    checksum: desired_checksum.clone(),
                    error_message: None,
                    simulated: true,
                },
            )
            .await?;
            format!("Simulated DELAYED_ACK applied for v{}", desired_ver)
        }
        SimulationAction::DuplicateAck => {
            for _ in 0..2 {
                process_device_ack(
                    state,
                    AckInput {
                        device_id: device.device_id.clone(),
                        correlation_id: latest_corr.clone(),
                        version_number: desired_ver,
                        status: PerDeviceStatus::Applied,
                        checksum: desired_checksum.clone(),
                        error_message: None,
                        simulated: true,
                    },
                )
                .await?;
            }
            format!(
                "Simulated DUPLICATE_ACK idempotently handled for v{}",
                desired_ver
            )
        }
        SimulationAction::OutdatedConfig => {
            let stale_ver = device.reported_version.saturating_sub(1);
            process_device_ack(
                state,
                AckInput {
                    device_id: device.device_id.clone(),
                    correlation_id: latest_corr.clone(),
                    version_number: stale_ver,
                    status: PerDeviceStatus::Applied,
                    checksum: desired_checksum.clone(),
                    error_message: None,
                    simulated: true,
                },
            )
            .await?;
            format!(
                "Simulated OUTDATED_CONFIG ack v{} safely ignored",
                stale_ver
            )
        }
        SimulationAction::IncompatibleAppVersion => {
            process_device_ack(
                state,
                AckInput {
                    device_id: device.device_id.clone(),
                    correlation_id: latest_corr.clone(),
                    version_number: desired_ver,
                    status: PerDeviceStatus::Failed,
                    checksum: desired_checksum.clone(),
                    error_message: Some(format!(
                        "Incompatible Android app versionCode {} for requested configuration",
                        device.app_version_code
                    )),
                    simulated: true,
                },
            )
            .await?;
            "Simulated INCOMPATIBLE_APP_VERSION failure".to_string()
        }
        SimulationAction::NetworkInterruption => {
            device.connection_status = ConnectionStatus::Offline;
            device.sync_status = SyncStatus::Pending;
            device.updated_at = now;
            state.repos.devices.update_device(device.clone()).await?;
            "Simulated NETWORK_INTERRUPTION: device dropped offline".to_string()
        }
        SimulationAction::DeviceRestart => {
            device.connection_status = ConnectionStatus::Online;
            device.last_seen_at = Some(now);
            device.updated_at = now;
            state.repos.devices.update_device(device.clone()).await?;
            "Simulated DEVICE_RESTART completed".to_string()
        }
        SimulationAction::ChecksumMismatch => {
            process_device_ack(
                state,
                AckInput {
                    device_id: device.device_id.clone(),
                    correlation_id: latest_corr.clone(),
                    version_number: desired_ver,
                    status: PerDeviceStatus::Applied,
                    checksum: "deadbeef00000000mismatch".to_string(),
                    error_message: None,
                    simulated: true,
                },
            )
            .await?;
            "Simulated CHECKSUM_MISMATCH rejected and marked FAILED".to_string()
        }
    };

    state
        .transport
        .record_incoming(
            &device.device_id,
            MqttTopicBuilder::status(&device.device_id),
            serde_json::json!({ "action": format!("{:?}", action), "message": msg }),
            latest_corr,
            "SIMULATED".to_string(),
        )
        .await?;

    state
        .repos
        .devices
        .add_device_activity(DeviceActivityEntry {
            id: Uuid::new_v4().to_string(),
            device_id: device.device_id.clone(),
            event_type: format!("SIM_{:?}", action).to_uppercase(),
            message: msg.clone(),
            simulated: true,
            created_at: now,
        })
        .await?;

    state.emit_sse(
        "simulator.event",
        None,
        true,
        serde_json::json!({
            "device_id": device.device_id,
            "action": format!("{:?}", action),
            "message": msg
        }),
    );

    Ok(SimulationResult {
        device_id: device.device_id,
        action: format!("{:?}", action),
        message: msg,
        simulated: true,
    })
}
