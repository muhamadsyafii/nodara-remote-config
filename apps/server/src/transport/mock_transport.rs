use async_trait::async_trait;
use chrono::Utc;
use std::collections::VecDeque;
use tokio::sync::RwLock;
use uuid::Uuid;

use crate::domain::operations::MqttMessageLog;
use crate::shared::AppError;
use crate::transport::{
    sanitize_message, sanitize_payload, MessageEnvelope, MessagingTransport,
    TransportConnectionState, TransportStats,
};

pub struct MockTransport {
    client_id: String,
    published_count: RwLock<u64>,
    received_count: RwLock<u64>,
    failed_count: RwLock<u64>,
    messages: RwLock<VecDeque<MqttMessageLog>>,
    max_logs: usize,
}

impl MockTransport {
    pub fn new(client_id: String) -> Self {
        Self {
            client_id,
            published_count: RwLock::new(0),
            received_count: RwLock::new(0),
            failed_count: RwLock::new(0),
            messages: RwLock::new(VecDeque::with_capacity(500)),
            max_logs: 500,
        }
    }

    async fn push_log(&self, entry: MqttMessageLog) {
        let mut guard = self.messages.write().await;
        if guard.len() >= self.max_logs {
            guard.pop_back();
        }
        guard.push_front(entry);
    }
}

#[async_trait]
impl MessagingTransport for MockTransport {
    async fn monitor_topic(&self) -> Option<String> {
        None
    }

    async fn set_monitor_topic(&self, _topic: String) -> Result<(), AppError> {
        Err(AppError::ServiceUnavailable(
            "MQTT live monitor is disabled in Mock Mode".to_string(),
        ))
    }

    async fn publish(&self, envelope: MessageEnvelope) -> Result<(), AppError> {
        {
            let mut count = self.published_count.write().await;
            *count += 1;
        }
        let sanitized = sanitize_message(&envelope.topic, &envelope.payload);
        let log = MqttMessageLog {
            id: Uuid::new_v4().to_string(),
            device_id: envelope.device_id,
            topic: envelope.topic,
            direction: "OUTBOUND".to_string(),
            qos: envelope.qos,
            retained: envelope.retained,
            correlation_id: envelope.correlation_id,
            sanitized_payload: sanitized,
            ack_status: "PUBLISHED_MOCK".to_string(),
            simulated: true,
            created_at: Utc::now(),
        };
        self.push_log(log).await;
        Ok(())
    }

    async fn record_incoming(
        &self,
        device_id: &str,
        topic: String,
        payload: serde_json::Value,
        correlation_id: String,
        ack_status: String,
    ) -> Result<(), AppError> {
        {
            let mut count = self.received_count.write().await;
            *count += 1;
        }
        if ack_status == "FAILED" || ack_status == "CHECKSUM_MISMATCH" {
            let mut failed = self.failed_count.write().await;
            *failed += 1;
        }
        let log = MqttMessageLog {
            id: Uuid::new_v4().to_string(),
            device_id: device_id.to_string(),
            topic,
            direction: "INBOUND".to_string(),
            qos: 1,
            retained: false,
            correlation_id,
            sanitized_payload: sanitize_payload(&payload),
            ack_status,
            simulated: true,
            created_at: Utc::now(),
        };
        self.push_log(log).await;
        Ok(())
    }

    async fn stats(&self) -> TransportStats {
        TransportStats {
            state: TransportConnectionState::MockTransport,
            mode: "MOCK_TRANSPORT".to_string(),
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
        let mut guard = self.messages.write().await;
        guard.clear();
    }
}
