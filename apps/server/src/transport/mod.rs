pub mod mock_transport;
pub mod mqtt_transport;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::domain::operations::MqttMessageLog;
use crate::shared::AppError;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum TransportConnectionState {
    MockTransport,
    NotConnected,
    Connected,
    Reconnecting,
    SubscriptionRejected,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct TransportStats {
    pub state: TransportConnectionState,
    pub mode: String,
    pub client_id: String,
    pub published_count: u64,
    pub received_count: u64,
    pub failed_count: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MessageEnvelope {
    pub correlation_id: String,
    pub device_id: String,
    pub topic: String,
    pub qos: u8,
    pub retained: bool,
    pub payload: serde_json::Value,
    pub timestamp: DateTime<Utc>,
}

pub struct MqttTopicBuilder;

impl MqttTopicBuilder {
    pub fn config_desired(device_id: &str) -> String {
        format!("fleet/v1/devices/{}/config/desired", device_id)
    }
    pub fn config_reported(device_id: &str) -> String {
        format!("fleet/v1/devices/{}/config/reported", device_id)
    }
    pub fn config_ack(device_id: &str) -> String {
        format!("fleet/v1/devices/{}/config/ack", device_id)
    }
    pub fn status(device_id: &str) -> String {
        format!("fleet/v1/devices/{}/status", device_id)
    }
    pub fn heartbeat(device_id: &str) -> String {
        format!("fleet/v1/devices/{}/heartbeat", device_id)
    }
    pub fn commands_request(device_id: &str) -> String {
        format!("fleet/v1/devices/{}/commands/request", device_id)
    }
    pub fn commands_result(device_id: &str) -> String {
        format!("fleet/v1/devices/{}/commands/result", device_id)
    }
}

pub fn sanitize_payload(payload: &serde_json::Value) -> serde_json::Value {
    match payload {
        serde_json::Value::Object(map) => {
            let mut out = serde_json::Map::new();
            for (k, v) in map {
                let lower = k.to_lowercase();
                if lower.contains("token")
                    || lower.contains("password")
                    || lower.contains("secret")
                    || lower.contains("private_key")
                    || lower.contains("certificate")
                {
                    out.insert(
                        k.clone(),
                        serde_json::Value::String("[REDACTED]".to_string()),
                    );
                } else {
                    out.insert(k.clone(), sanitize_payload(v));
                }
            }
            serde_json::Value::Object(out)
        }
        serde_json::Value::Array(arr) => {
            serde_json::Value::Array(arr.iter().map(sanitize_payload).collect())
        }
        other => other.clone(),
    }
}

pub fn sanitize_message(topic: &str, payload: &serde_json::Value) -> serde_json::Value {
    let mut sanitized = sanitize_payload(payload);
    if topic.ends_with("/config/desired") {
        if payload.get("config").is_some() {
            sanitized["config"] = serde_json::Value::String("[REDACTED CONFIG]".into());
        }
        if payload.get("config_json").is_some() {
            sanitized["config_json"] = serde_json::Value::String("[REDACTED CONFIG]".into());
        }
    }
    sanitized
}

#[cfg(test)]
mod tests {
    use super::sanitize_message;

    #[test]
    fn desired_config_is_redacted_even_when_secret_key_has_an_unusual_name() {
        let payload = serde_json::json!({
            "device_id": "player-01",
            "config": { "opaque_custom_field": "private-value" },
            "config_json": "{\"opaque_custom_field\":\"private-value\"}"
        });
        let result = sanitize_message("fleet/v1/devices/player-01/config/desired", &payload);
        assert_eq!(result["config"], "[REDACTED CONFIG]");
        assert_eq!(result["config_json"], "[REDACTED CONFIG]");
        assert_eq!(result["device_id"], "player-01");
    }
}

#[async_trait]
pub trait MessagingTransport: Send + Sync {
    async fn monitor_topic(&self) -> Option<String>;
    async fn set_monitor_topic(&self, topic: String) -> Result<(), AppError>;
    async fn publish(&self, envelope: MessageEnvelope) -> Result<(), AppError>;
    async fn record_incoming(
        &self,
        device_id: &str,
        topic: String,
        payload: serde_json::Value,
        correlation_id: String,
        ack_status: String,
    ) -> Result<(), AppError>;
    async fn stats(&self) -> TransportStats;
    async fn list_messages(
        &self,
        device_id: Option<String>,
        topic: Option<String>,
        direction: Option<String>,
        status: Option<String>,
        limit: usize,
    ) -> Vec<MqttMessageLog>;
    async fn clear_messages(&self);
}
