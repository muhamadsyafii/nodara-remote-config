use std::{env, net::IpAddr};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AppMode {
    Mock,
    Connected,
}

#[derive(Debug, Clone)]
pub struct AppConfig {
    pub app_name: String,
    pub app_env: String,
    pub app_mode: AppMode,
    pub http_host: String,
    pub http_port: u16,
    pub cors_origin: String,
    pub session_secret: String,
    pub cookie_secure: bool,
    pub mock_auth_enabled: bool,
    pub database_driver: String,
    pub database_url: Option<String>,
    pub database_max_connections: u32,
    pub mqtt_enabled: bool,
    pub mqtt_host: Option<String>,
    pub mqtt_port: u16,
    pub mqtt_client_id: String,
    pub mqtt_username: Option<String>,
    pub mqtt_password: Option<String>,
    pub mqtt_tls_enabled: bool,
    pub mqtt_allow_insecure_dev_config: bool,
    pub simulator_default_delay_ms: u64,
    pub simulator_default_failure_rate: f64,
}

impl AppConfig {
    pub fn from_env() -> Result<Self, String> {
        let app_name =
            env::var("APP_NAME").unwrap_or_else(|_| "Remote Config Platform".to_string());
        let app_env = env::var("APP_ENV").unwrap_or_else(|_| "development".to_string());

        let app_mode = if let Ok(mock_flag) = env::var("MOCK_MODE") {
            match mock_flag.trim().to_lowercase().as_str() {
                "true" | "1" | "yes" => AppMode::Mock,
                "false" | "0" | "no" => AppMode::Connected,
                other => {
                    return Err(format!(
                        "Invalid MOCK_MODE '{}'. Expected 'true' or 'false'.",
                        other
                    ))
                }
            }
        } else {
            let mode_str = env::var("APP_MODE").unwrap_or_else(|_| "mock".to_string());
            match mode_str.to_lowercase().as_str() {
                "mock" => AppMode::Mock,
                "connected" => AppMode::Connected,
                other => {
                    return Err(format!(
                        "Invalid APP_MODE '{}'. Expected 'mock' or 'connected'.",
                        other
                    ))
                }
            }
        };

        let mock_auth_enabled = env::var("MOCK_AUTH_ENABLED")
            .unwrap_or_else(|_| {
                if app_mode == AppMode::Mock {
                    "true".to_string()
                } else {
                    "false".to_string()
                }
            })
            .parse::<bool>()
            .unwrap_or(false);

        if app_env.eq_ignore_ascii_case("production") && mock_auth_enabled {
            return Err("MOCK_AUTH_ENABLED cannot be true when APP_ENV=production".to_string());
        }

        if app_env.eq_ignore_ascii_case("production") && app_mode == AppMode::Mock {
            return Err("APP_MODE=mock is not allowed when APP_ENV=production".to_string());
        }

        let mqtt_allow_insecure_dev_config = env::var("MQTT_ALLOW_INSECURE_DEV_CONFIG")
            .ok()
            .and_then(|v| v.parse::<bool>().ok())
            .unwrap_or(false);
        if mqtt_allow_insecure_dev_config {
            if !app_env.eq_ignore_ascii_case("development") {
                return Err(
                    "MQTT_ALLOW_INSECURE_DEV_CONFIG requires APP_ENV=development".to_string(),
                );
            }
            if env::var("MQTT_TLS_ENABLED").ok().as_deref() != Some("false") {
                return Err(
                    "MQTT_ALLOW_INSECURE_DEV_CONFIG requires MQTT_TLS_ENABLED=false".to_string(),
                );
            }
            let host = env::var("MQTT_HOST").unwrap_or_default();
            let is_private = match host.parse::<IpAddr>() {
                Ok(IpAddr::V4(ip)) => ip.is_private() || ip.is_loopback(),
                Ok(IpAddr::V6(ip)) => ip.is_unique_local() || ip.is_loopback(),
                Err(_) => false,
            };
            if !is_private {
                return Err("MQTT_ALLOW_INSECURE_DEV_CONFIG requires MQTT_HOST to be a private or loopback IP address".to_string());
            }
        }

        let database_url = env::var("DATABASE_URL")
            .ok()
            .filter(|s| !s.trim().is_empty());
        if app_mode == AppMode::Connected && database_url.is_none() {
            return Err("DATABASE_URL must be configured when APP_MODE=connected (no silent fallback to Mock Mode).".to_string());
        }

        let session_secret = env::var("SESSION_SECRET").unwrap_or_else(|_| {
            "dev-only-ephemeral-session-secret-change-in-prod-32chars".to_string()
        });
        if app_env.eq_ignore_ascii_case("production") && session_secret.len() < 32 {
            return Err("SESSION_SECRET must be at least 32 characters in production".to_string());
        }

        Ok(Self {
            app_name,
            app_env,
            app_mode,
            http_host: env::var("HTTP_HOST").unwrap_or_else(|_| "127.0.0.1".to_string()),
            http_port: env::var("HTTP_PORT")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(8080),
            cors_origin: env::var("CORS_ORIGIN")
                .unwrap_or_else(|_| "http://localhost:5173".to_string()),
            session_secret,
            cookie_secure: env::var("COOKIE_SECURE")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(false),
            mock_auth_enabled,
            database_driver: env::var("DATABASE_DRIVER").unwrap_or_else(|_| "mysql".to_string()),
            database_url,
            database_max_connections: env::var("DATABASE_MAX_CONNECTIONS")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(20),
            mqtt_enabled: env::var("MQTT_ENABLED")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(false),
            mqtt_host: env::var("MQTT_HOST").ok().filter(|s| !s.trim().is_empty()),
            mqtt_port: env::var("MQTT_PORT")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(8883),
            mqtt_client_id: env::var("MQTT_CLIENT_ID")
                .unwrap_or_else(|_| "rcp-server-01".to_string()),
            mqtt_username: env::var("MQTT_USERNAME")
                .ok()
                .filter(|s| !s.trim().is_empty()),
            mqtt_password: env::var("MQTT_PASSWORD")
                .ok()
                .filter(|s| !s.trim().is_empty()),
            mqtt_tls_enabled: env::var("MQTT_TLS_ENABLED")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(true),
            mqtt_allow_insecure_dev_config,
            simulator_default_delay_ms: env::var("SIMULATOR_DEFAULT_DELAY_MS")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(250),
            simulator_default_failure_rate: env::var("SIMULATOR_DEFAULT_FAILURE_RATE")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(0.0),
        })
    }
}
