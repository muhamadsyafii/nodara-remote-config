use std::net::SocketAddr;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

use remote_config_server::{config::AppConfig, create_app_state, http::build_router};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let dotenv_res = dotenvy::dotenv_override();

    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "remote_config_server=info,tower_http=info".into()),
        )
        .with(tracing_subscriber::fmt::layer())
        .init();

    if let Err(e) = dotenv_res {
        tracing::warn!(error = %e, "Failed to load .env file");
    }

    let config = AppConfig::from_env().map_err(|e| {
        tracing::error!(error = %e, "Configuration error");
        e
    })?;

    let addr: SocketAddr = format!("{}:{}", config.http_host, config.http_port).parse()?;
    let app_name = config.app_name.clone();
    let app_mode = format!("{:?}", config.app_mode);

    let state = create_app_state(config).await?;
    let router = build_router(state);

    tracing::info!(
        app_name = %app_name,
        mode = %app_mode,
        address = %addr,
        "Starting Remote Config & Fleet Management Server"
    );

    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, router).await?;

    Ok(())
}
