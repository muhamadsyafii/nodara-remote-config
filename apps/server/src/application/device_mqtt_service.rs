use chrono::Utc;
use uuid::Uuid;

use crate::application::{
    deployment_service::{process_device_ack, AckInput},
    AppState,
};
use crate::domain::{
    deployment::PerDeviceStatus,
    device::{ConnectionStatus, DeviceActivityEntry},
};
use crate::shared::AppError;
use crate::transport::mqtt_transport::DeviceMqttMessage;

pub async fn handle_message(state: &AppState, message: DeviceMqttMessage) -> Result<(), AppError> {
    match message {
        DeviceMqttMessage::Status { device_id, online } => {
            let Some(mut device) = state.repos.devices.get_device(&device_id).await? else {
                return Err(AppError::NotFound(format!(
                    "Unknown MQTT device {device_id}"
                )));
            };
            if !device.is_active || device.is_simulated {
                return Err(AppError::Forbidden(
                    "Device is inactive or simulated".into(),
                ));
            }
            let now = Utc::now();
            device.connection_status = if online {
                ConnectionStatus::Online
            } else {
                ConnectionStatus::Offline
            };
            if online {
                device.last_seen_at = Some(now);
            }
            device.updated_at = now;
            state.repos.devices.update_device(device).await?;
            state
                .transport
                .record_incoming(
                    &device_id,
                    crate::transport::MqttTopicBuilder::status(&device_id),
                    serde_json::json!({ "state": if online { "ONLINE" } else { "OFFLINE" } }),
                    Uuid::new_v4().to_string(),
                    "RECEIVED_MQTT".to_string(),
                )
                .await?;
            state
                .repos
                .devices
                .add_device_activity(DeviceActivityEntry {
                    id: Uuid::new_v4().to_string(),
                    device_id: device_id.clone(),
                    event_type: if online {
                        "MQTT_CONNECTED"
                    } else {
                        "MQTT_DISCONNECTED"
                    }
                    .into(),
                    message: if online {
                        "Player connected to MQTT"
                    } else {
                        "Player disconnected from MQTT"
                    }
                    .into(),
                    simulated: false,
                    created_at: now,
                })
                .await?;
            state.emit_sse(
                "device.mqtt_status",
                None,
                false,
                serde_json::json!({ "device_id": device_id, "online": online }),
            );
        }
        DeviceMqttMessage::Ack { device_id, payload } => {
            let Some(device) = state.repos.devices.get_device(&device_id).await? else {
                return Err(AppError::NotFound(format!(
                    "Unknown MQTT device {device_id}"
                )));
            };
            if !device.is_active || device.is_simulated {
                return Err(AppError::Forbidden(
                    "Device is inactive or simulated".into(),
                ));
            }
            let correlation_id = payload
                .get("correlation_id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| AppError::Validation("Missing correlation_id".into()))?;
            let version_number = payload
                .get("version_number")
                .and_then(|v| v.as_i64())
                .ok_or_else(|| AppError::Validation("Missing version_number".into()))?;
            let checksum = payload
                .get("checksum")
                .and_then(|v| v.as_str())
                .ok_or_else(|| AppError::Validation("Missing checksum".into()))?;
            let status = serde_json::from_value::<PerDeviceStatus>(
                payload
                    .get("status")
                    .cloned()
                    .ok_or_else(|| AppError::Validation("Missing status".into()))?,
            )
            .map_err(|_| AppError::Validation("Invalid ACK status".into()))?;
            if !matches!(
                status,
                PerDeviceStatus::Received
                    | PerDeviceStatus::Applying
                    | PerDeviceStatus::Applied
                    | PerDeviceStatus::Failed
            ) {
                return Err(AppError::Validation("Unsupported ACK status".into()));
            }
            let error_message = payload
                .get("error_message")
                .and_then(|v| v.as_str())
                .map(str::to_owned);
            process_device_ack(
                state,
                AckInput {
                    device_id,
                    correlation_id: correlation_id.to_owned(),
                    version_number,
                    status,
                    checksum: checksum.to_owned(),
                    error_message,
                    simulated: false,
                },
            )
            .await?;
        }
    }
    Ok(())
}
