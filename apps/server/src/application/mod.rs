pub mod auth_service;
pub mod config_service;
pub mod deployment_service;
pub mod device_mqtt_service;
pub mod resolution_service;
pub mod secret_crypto;
pub mod simulator_service;

use std::sync::Arc;
use tokio::sync::broadcast;

use crate::config::AppConfig;
use crate::repositories::Repositories;
use crate::shared::SseEventPayload;
use crate::transport::MessagingTransport;

#[derive(Clone)]
pub struct AppState {
    pub config: AppConfig,
    pub repos: Repositories,
    pub transport: Arc<dyn MessagingTransport>,
    pub sse_tx: broadcast::Sender<SseEventPayload>,
}

impl AppState {
    pub fn emit_sse(
        &self,
        event_type: &str,
        correlation_id: Option<String>,
        simulated: bool,
        data: serde_json::Value,
    ) {
        let payload = SseEventPayload {
            event_type: event_type.to_string(),
            correlation_id,
            simulated,
            data,
            timestamp: chrono::Utc::now(),
        };
        let _ = self.sse_tx.send(payload);
    }
}
