use async_trait::async_trait;
use chrono::Utc;
use rumqttc::{AsyncClient, Event, MqttOptions, Packet, QoS, SubscribeReasonCode, Transport};
use std::collections::VecDeque;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{mpsc, RwLock};
use uuid::Uuid;

use crate::domain::operations::MqttMessageLog;
use crate::shared::AppError;
use crate::transport::{
    sanitize_message, sanitize_payload, MessageEnvelope, MessagingTransport,
    TransportConnectionState, TransportStats,
};

/// Narrow diagnostic subscription. It does not consume Android configuration topics.
pub const MANUAL_TEST_TOPIC: &str = "nodara/test/manual";
const DEVICE_STATUS_FILTER: &str = "fleet/v1/devices/+/status";
const DEVICE_ACK_FILTER: &str = "fleet/v1/devices/+/config/ack";

pub fn valid_device_id(device_id: &str) -> bool {
    !device_id.is_empty()
        && device_id.len() <= 128
        && device_id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

#[derive(Debug)]
pub enum DeviceMqttMessage {
    Status {
        device_id: String,
        online: bool,
    },
    Ack {
        device_id: String,
        payload: serde_json::Value,
    },
}

fn device_message(topic: &str, bytes: &[u8]) -> Option<DeviceMqttMessage> {
    if bytes.len() > 65_536 {
        return None;
    }
    let parts: Vec<_> = topic.split('/').collect();
    if parts.len() < 5 || parts[0..3] != ["fleet", "v1", "devices"] {
        return None;
    }
    let device_id = parts[3];
    if !valid_device_id(device_id) {
        return None;
    }
    let payload = serde_json::from_slice::<serde_json::Value>(bytes).ok()?;
    match parts.as_slice() {
        [_, _, _, _, "status"] => {
            let state = payload.get("state")?.as_str()?;
            match state {
                "ONLINE" => Some(DeviceMqttMessage::Status {
                    device_id: device_id.into(),
                    online: true,
                }),
                "OFFLINE" => Some(DeviceMqttMessage::Status {
                    device_id: device_id.into(),
                    online: false,
                }),
                _ => None,
            }
        }
        [_, _, _, _, "config", "ack"] if payload.is_object() => Some(DeviceMqttMessage::Ack {
            device_id: device_id.into(),
            payload,
        }),
        _ => None,
    }
}

pub fn valid_monitor_topic(topic: &str) -> bool {
    !topic.is_empty()
        && topic.len() <= 128
        && !topic.starts_with('$')
        && !topic.starts_with('/')
        && !topic.ends_with('/')
        && !topic.contains("//")
        && !topic
            .chars()
            .any(|c| c.is_control() || c.is_whitespace() || c == '+' || c == '#')
}

#[cfg(test)]
mod monitor_topic_tests {
    use super::{
        device_message, monitor_payload, valid_device_id, valid_monitor_topic, DeviceMqttMessage,
    };

    #[test]
    fn monitor_redacts_full_desired_config() {
        let payload =
            br#"{"config":{"custom":"private"},"config_json":"{\"custom\":\"private\"}"}"#;
        let result = monitor_payload("fleet/v1/devices/player-1/config/desired", payload);
        assert_eq!(result["config"], "[REDACTED CONFIG]");
        assert_eq!(result["config_json"], "[REDACTED CONFIG]");
    }

    #[test]
    fn accepts_exact_topics_and_rejects_wildcards() {
        assert!(valid_monitor_topic("nodara/test/manual"));
        assert!(valid_monitor_topic("fleet/v1/devices/player-1/status"));
        for topic in ["", "#", "fleet/+/status", "$SYS/broker", "a//b", "a/b\n"] {
            assert!(
                !valid_monitor_topic(topic),
                "unexpectedly accepted {topic:?}"
            );
        }
    }

    #[test]
    fn device_topics_require_exact_safe_identity_and_payload() {
        assert!(valid_device_id("player_01"));
        assert!(!valid_device_id("player/01"));
        assert!(matches!(
            device_message("fleet/v1/devices/player_01/status", br#"{"state":"ONLINE"}"#),
            Some(DeviceMqttMessage::Status { device_id, online: true }) if device_id == "player_01"
        ));
        assert!(matches!(
            device_message("fleet/v1/devices/player_01/config/ack", br#"{"status":"APPLIED"}"#),
            Some(DeviceMqttMessage::Ack { device_id, .. }) if device_id == "player_01"
        ));
        assert!(device_message(
            "fleet/v1/devices/player/01/status",
            br#"{"state":"ONLINE"}"#
        )
        .is_none());
        assert!(device_message(
            "fleet/v1/devices/player_01/status",
            br#"{"state":"UNKNOWN"}"#
        )
        .is_none());
    }
}

fn monitor_payload(topic: &str, bytes: &[u8]) -> serde_json::Value {
    if bytes.len() > 4096 {
        return serde_json::json!({ "message": "[PAYLOAD TOO LARGE]", "bytes": bytes.len() });
    }
    match serde_json::from_slice::<serde_json::Value>(bytes) {
        Ok(value) => sanitize_message(topic, &value),
        Err(_) => match std::str::from_utf8(bytes) {
            Ok(_) if topic.ends_with("/config/desired") => {
                serde_json::json!({ "text": "[REDACTED CONFIG]" })
            }
            Ok(text)
                if !["token", "password", "secret", "private_key"]
                    .iter()
                    .any(|word| text.to_ascii_lowercase().contains(word)) =>
            {
                serde_json::json!({ "text": text })
            }
            Ok(_) => serde_json::json!({ "text": "[REDACTED]" }),
            Err(_) => serde_json::json!({ "message": "[BINARY PAYLOAD]", "bytes": bytes.len() }),
        },
    }
}

pub struct MqttTransport {
    client_id: String,
    enabled: bool,
    tls_enabled: bool,
    allow_insecure_dev_config: bool,
    client: Option<AsyncClient>,
    state: Arc<RwLock<TransportConnectionState>>,
    published_count: Arc<RwLock<u64>>,
    received_count: Arc<RwLock<u64>>,
    failed_count: Arc<RwLock<u64>>,
    messages: Arc<RwLock<VecDeque<MqttMessageLog>>>,
    monitor_topic: Arc<RwLock<String>>,
}

impl MqttTransport {
    pub fn new_disabled(client_id: String) -> Self {
        Self {
            client_id,
            enabled: false,
            tls_enabled: false,
            allow_insecure_dev_config: false,
            client: None,
            state: Arc::new(RwLock::new(TransportConnectionState::NotConnected)),
            published_count: Arc::new(RwLock::new(0)),
            received_count: Arc::new(RwLock::new(0)),
            failed_count: Arc::new(RwLock::new(0)),
            messages: Arc::new(RwLock::new(VecDeque::with_capacity(500))),
            monitor_topic: Arc::new(RwLock::new(MANUAL_TEST_TOPIC.to_string())),
        }
    }

    pub fn connect(
        client_id: String,
        host: String,
        port: u16,
        username: Option<String>,
        password: Option<String>,
        tls_enabled: bool,
        allow_insecure_dev_config: bool,
        initial_monitor_topic: String,
        inbound_tx: Option<mpsc::Sender<DeviceMqttMessage>>,
    ) -> Self {
        let mut opts = MqttOptions::new(client_id.clone(), host, port);
        opts.set_keep_alive(Duration::from_secs(30));
        if tls_enabled {
            opts.set_transport(Transport::tls_with_default_config());
        }
        if let (Some(u), Some(p)) = (username, password) {
            opts.set_credentials(u, p);
        }

        let (client, mut eventloop) = AsyncClient::new(opts, 128);
        let subscriber = client.clone();
        let state = Arc::new(RwLock::new(TransportConnectionState::Reconnecting));
        let state_clone = state.clone();
        let received_count = Arc::new(RwLock::new(0_u64));
        let received_count_clone = received_count.clone();
        let messages = Arc::new(RwLock::new(VecDeque::with_capacity(500)));
        let messages_clone = messages.clone();
        let monitor_topic = Arc::new(RwLock::new(initial_monitor_topic));
        let monitor_topic_clone = monitor_topic.clone();

        tokio::spawn(async move {
            loop {
                match eventloop.poll().await {
                    Ok(Event::Incoming(Packet::ConnAck(_))) => {
                        *state_clone.write().await = TransportConnectionState::Connected;
                        tracing::info!("Connected to MQTT broker");
                        let topic = monitor_topic_clone.read().await.clone();
                        if let Err(error) = subscriber.subscribe(&topic, QoS::AtMostOnce).await {
                            tracing::warn!(%error, %topic, "Monitor topic subscription failed");
                        }
                        for filter in [DEVICE_STATUS_FILTER, DEVICE_ACK_FILTER] {
                            if let Err(error) = subscriber.subscribe(filter, QoS::AtLeastOnce).await
                            {
                                tracing::warn!(%error, %filter, "Device topic subscription failed");
                            }
                        }
                    }
                    Ok(Event::Incoming(Packet::Publish(publish))) => {
                        if publish.topic == *monitor_topic_clone.read().await {
                            *received_count_clone.write().await += 1;
                            let mut guard = messages_clone.write().await;
                            if guard.len() >= 500 {
                                guard.pop_back();
                            }
                            guard.push_front(MqttMessageLog {
                                id: Uuid::new_v4().to_string(),
                                device_id: "manual-test".to_string(),
                                topic: publish.topic.clone(),
                                direction: "INBOUND".to_string(),
                                qos: match publish.qos {
                                    QoS::AtMostOnce => 0,
                                    QoS::AtLeastOnce => 1,
                                    QoS::ExactlyOnce => 2,
                                },
                                retained: publish.retain,
                                correlation_id: Uuid::new_v4().to_string(),
                                sanitized_payload: monitor_payload(
                                    &publish.topic,
                                    &publish.payload,
                                ),
                                ack_status: "RECEIVED_MQTT".to_string(),
                                simulated: false,
                                created_at: Utc::now(),
                            });
                        }
                        if let (Some(sender), Some(message)) = (
                            &inbound_tx,
                            device_message(&publish.topic, &publish.payload),
                        ) {
                            if let Err(error) = sender.try_send(message) {
                                tracing::warn!(%error, "Device MQTT event queue is full or closed");
                            }
                        }
                    }
                    Ok(Event::Incoming(Packet::SubAck(ack))) => {
                        if ack.return_codes.contains(&SubscribeReasonCode::Failure) {
                            *state_clone.write().await =
                                TransportConnectionState::SubscriptionRejected;
                            tracing::error!(
                                packet_id = ack.pkid,
                                "MQTT subscription rejected by broker ACL"
                            );
                        }
                    }
                    Ok(_) => {}
                    Err(e) => {
                        *state_clone.write().await = TransportConnectionState::Reconnecting;
                        tracing::warn!(error = %e, "MQTT eventloop error, retrying in 5s");
                        tokio::time::sleep(Duration::from_secs(5)).await;
                    }
                }
            }
        });

        Self {
            client_id,
            enabled: true,
            tls_enabled,
            allow_insecure_dev_config,
            client: Some(client),
            state,
            published_count: Arc::new(RwLock::new(0)),
            received_count,
            failed_count: Arc::new(RwLock::new(0)),
            messages,
            monitor_topic,
        }
    }

    async fn push_log(&self, entry: MqttMessageLog) {
        let mut guard = self.messages.write().await;
        if guard.len() >= 500 {
            guard.pop_back();
        }
        guard.push_front(entry);
    }
}

#[async_trait]
impl MessagingTransport for MqttTransport {
    async fn monitor_topic(&self) -> Option<String> {
        if self.enabled {
            Some(self.monitor_topic.read().await.clone())
        } else {
            None
        }
    }

    async fn set_monitor_topic(&self, topic: String) -> Result<(), AppError> {
        let Some(client) = &self.client else {
            return Err(AppError::ServiceUnavailable(
                "MQTT transport is disabled".to_string(),
            ));
        };
        let old = self.monitor_topic.read().await.clone();
        if topic == old {
            return Ok(());
        }
        client
            .subscribe(&topic, QoS::AtMostOnce)
            .await
            .map_err(|e| AppError::ServiceUnavailable(format!("MQTT subscribe failed: {e}")))?;
        *self.monitor_topic.write().await = topic;
        if let Err(error) = client.unsubscribe(&old).await {
            tracing::warn!(%error, %old, "Old monitor topic unsubscribe failed");
        }
        Ok(())
    }

    async fn publish(&self, envelope: MessageEnvelope) -> Result<(), AppError> {
        let Some(ref client) = self.client else {
            return Err(AppError::ServiceUnavailable(
                "MQTT transport is disabled (MQTT_ENABLED=false).".to_string(),
            ));
        };

        let qos = match envelope.qos {
            0 => QoS::AtMostOnce,
            2 => QoS::ExactlyOnce,
            _ => QoS::AtLeastOnce,
        };
        if envelope.topic.ends_with("/config/desired")
            && envelope.payload.get("config").is_some()
            && !self.tls_enabled
            && !self.allow_insecure_dev_config
        {
            return Err(AppError::ServiceUnavailable(
                "Full device configuration requires MQTT TLS or explicit development plaintext mode"
                    .to_string(),
            ));
        }
        let sanitized = sanitize_message(&envelope.topic, &envelope.payload);
        if !self.tls_enabled && !self.allow_insecure_dev_config && sanitized != envelope.payload {
            return Err(AppError::ServiceUnavailable(
                "Sensitive MQTT payload requires TLS or explicit development plaintext mode"
                    .to_string(),
            ));
        }
        let bytes = serde_json::to_vec(&envelope.payload)
            .map_err(|e| AppError::Internal(format!("MQTT payload serialize error: {}", e)))?;

        match client
            .publish(&envelope.topic, qos, envelope.retained, bytes)
            .await
        {
            Ok(()) => {
                *self.published_count.write().await += 1;
                self.push_log(MqttMessageLog {
                    id: Uuid::new_v4().to_string(),
                    device_id: envelope.device_id,
                    topic: envelope.topic,
                    direction: "OUTBOUND".to_string(),
                    qos: envelope.qos,
                    retained: envelope.retained,
                    correlation_id: envelope.correlation_id,
                    sanitized_payload: sanitized,
                    ack_status: "QUEUED_MQTT".to_string(),
                    simulated: false,
                    created_at: Utc::now(),
                })
                .await;
                Ok(())
            }
            Err(e) => {
                *self.failed_count.write().await += 1;
                Err(AppError::ServiceUnavailable(format!(
                    "Failed to publish to MQTT broker: {}",
                    e
                )))
            }
        }
    }

    async fn record_incoming(
        &self,
        device_id: &str,
        topic: String,
        payload: serde_json::Value,
        correlation_id: String,
        ack_status: String,
    ) -> Result<(), AppError> {
        *self.received_count.write().await += 1;
        self.push_log(MqttMessageLog {
            id: Uuid::new_v4().to_string(),
            device_id: device_id.to_string(),
            topic,
            direction: "INBOUND".to_string(),
            qos: 1,
            retained: false,
            correlation_id,
            sanitized_payload: sanitize_payload(&payload),
            ack_status,
            simulated: false,
            created_at: Utc::now(),
        })
        .await;
        Ok(())
    }

    async fn stats(&self) -> TransportStats {
        TransportStats {
            state: self.state.read().await.clone(),
            mode: if self.enabled {
                "LIVE_MQTT".to_string()
            } else {
                "MQTT_DISABLED".to_string()
            },
            client_id: self.client_id.clone(),
            published_count: *self.published_count.read().await,
            received_count: *self.received_count.read().await,
            failed_count: *self.failed_count.read().await,
        }
    }

    async fn list_messages(
        &self,
        device_id: Option<String>,
        topic: Option<String>,
        direction: Option<String>,
        status: Option<String>,
        limit: usize,
    ) -> Vec<MqttMessageLog> {
        let guard = self.messages.read().await;
        guard
            .iter()
            .filter(|m| {
                device_id
                    .as_ref()
                    .map(|d| m.device_id.to_lowercase().contains(&d.to_lowercase()))
                    .unwrap_or(true)
            })
            .filter(|m| {
                topic
                    .as_ref()
                    .map(|t| m.topic.to_lowercase().contains(&t.to_lowercase()))
                    .unwrap_or(true)
            })
            .filter(|m| {
                direction
                    .as_ref()
                    .map(|dir| m.direction.eq_ignore_ascii_case(dir))
                    .unwrap_or(true)
            })
            .filter(|m| {
                status
                    .as_ref()
                    .map(|st| m.ack_status.eq_ignore_ascii_case(st))
                    .unwrap_or(true)
            })
            .take(limit)
            .cloned()
            .collect()
    }

    async fn clear_messages(&self) {
        self.messages.write().await.clear();
    }
}
