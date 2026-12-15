pub mod application;
pub mod config;
pub mod domain;
pub mod http;
pub mod middleware;
pub mod repositories;
pub mod shared;
pub mod transport;

use std::sync::Arc;
use tokio::sync::{broadcast, mpsc};

use crate::application::AppState;
use crate::config::{AppConfig, AppMode};
use crate::repositories::{in_memory::InMemoryStore, mysql::MySqlDatabase};
use crate::shared::SseEventPayload;
use crate::transport::{
    mock_transport::MockTransport,
    mqtt_transport::{valid_monitor_topic, DeviceMqttMessage, MqttTransport, MANUAL_TEST_TOPIC},
    MessagingTransport,
};

pub async fn create_app_state(config: AppConfig) -> Result<AppState, String> {
    let repos = match config.app_mode {
        AppMode::Mock => {
            let store = InMemoryStore::new(
                config.simulator_default_delay_ms,
                config.simulator_default_failure_rate,
            );
            store.into_repositories()
        }
        AppMode::Connected => {
            let db_url = config
                .database_url
                .as_deref()
                .ok_or_else(|| "DATABASE_URL is required in Connected Mode".to_string())?;
            let mysql = MySqlDatabase::connect(db_url, config.database_max_connections)
                .await
                .map_err(|e| format!("Connected Mode database startup failed: {}", e))?;
            mysql
                .run_migrations()
                .await
                .map_err(|e| format!("MySQL migration failed: {}", e))?;
            mysql
                .seed_if_empty()
                .await
                .map_err(|e| format!("MySQL initial seed failed: {}", e))?;
            mysql.into_repositories()
        }
    };

    let monitor_topic = repos
        .ops
        .list_settings()
        .await
        .map_err(|e| format!("Monitor setting load failed: {e}"))?
        .into_iter()
        .find(|setting| setting.key == "mqtt.monitor.topic")
        .and_then(|setting| setting.value.as_str().map(str::to_owned))
        .filter(|topic| valid_monitor_topic(topic))
        .unwrap_or_else(|| MANUAL_TEST_TOPIC.to_string());

    let (device_tx, mut device_rx) = mpsc::channel::<DeviceMqttMessage>(256);
    let transport: Arc<dyn MessagingTransport> = match config.app_mode {
        AppMode::Mock if !config.mqtt_enabled => {
            Arc::new(MockTransport::new(config.mqtt_client_id.clone()))
        }
        _ => {
            if config.mqtt_enabled {
                if config.mqtt_allow_insecure_dev_config {
                    tracing::warn!("Development MQTT plaintext mode enabled: full config and credentials traverse the LAN unencrypted");
                }
                let host = config
                    .mqtt_host
                    .clone()
                    .ok_or_else(|| "MQTT_HOST is required when MQTT_ENABLED=true".to_string())?;
                Arc::new(MqttTransport::connect(
                    config.mqtt_client_id.clone(),
                    host,
                    config.mqtt_port,
                    config.mqtt_username.clone(),
                    config.mqtt_password.clone(),
                    config.mqtt_tls_enabled,
                    config.mqtt_allow_insecure_dev_config,
                    monitor_topic,
                    Some(device_tx),
                ))
            } else {
                Arc::new(MqttTransport::new_disabled(config.mqtt_client_id.clone()))
            }
        }
    };

    let (sse_tx, _) = broadcast::channel::<SseEventPayload>(256);

    let state = AppState {
        config,
        repos,
        transport,
        sse_tx,
    };
    let inbound_state = state.clone();
    tokio::spawn(async move {
        while let Some(message) = device_rx.recv().await {
            if let Err(error) =
                application::device_mqtt_service::handle_message(&inbound_state, message).await
            {
                tracing::warn!(%error, "Device MQTT message rejected");
            }
        }
    });
    Ok(state)
}
