pub mod auth_handlers;
pub mod config_handlers;
pub mod deployment_handlers;
pub mod device_handlers;
pub mod operations_handlers;

use axum::{
    http::{header, Method},
    response::sse::{Event, KeepAlive, Sse},
    routing::{delete, get, post, put},
    Router,
};
use futures::stream::Stream;
use std::convert::Infallible;
use std::time::Duration;
use tokio_stream::wrappers::BroadcastStream;
use tokio_stream::StreamExt;
use tower_http::cors::CorsLayer;
use tower_http::request_id::{MakeRequestUuid, PropagateRequestIdLayer, SetRequestIdLayer};
use tower_http::trace::TraceLayer;
use utoipa::OpenApi;
use utoipa_swagger_ui::SwaggerUi;

use crate::application::AppState;
use crate::middleware::auth::AuthUser;

#[derive(OpenApi)]
#[openapi(
    paths(auth_handlers::login, auth_handlers::logout, auth_handlers::me,),
    components(schemas(auth_handlers::LoginRequest, auth_handlers::LoginResponse,)),
    info(
        title = "Remote Config & Fleet Management API",
        version = "1.0.0",
        description = "REST API for centralized Remote Configuration and Android Fleet Management"
    )
)]
pub struct ApiDoc;

async fn sse_events(
    axum::extract::State(state): axum::extract::State<AppState>,
    AuthUser(_user): AuthUser,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let rx = state.sse_tx.subscribe();
    let stream = BroadcastStream::new(rx).filter_map(|msg| match msg {
        Ok(payload) => {
            let json_str = serde_json::to_string(&payload).unwrap_or_else(|_| "{}".to_string());
            Some(Ok(Event::default()
                .event(payload.event_type)
                .data(json_str)))
        }
        Err(_) => None,
    });

    Sse::new(stream).keep_alive(
        KeepAlive::new()
            .interval(Duration::from_secs(15))
            .text("keep-alive"),
    )
}

pub fn build_router(state: AppState) -> Router {
    let origins: Vec<axum::http::HeaderValue> = state
        .config
        .cors_origin
        .split(',')
        .filter_map(|s| s.trim().parse::<axum::http::HeaderValue>().ok())
        .collect();

    let cors = CorsLayer::new()
        .allow_origin(origins)
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PUT,
            Method::PATCH,
            Method::DELETE,
            Method::OPTIONS,
        ])
        .allow_headers([
            header::CONTENT_TYPE,
            header::AUTHORIZATION,
            header::ACCEPT,
            header::HeaderName::from_static("x-csrf-token"),
        ])
        .allow_credentials(true);

    let api_v1 = Router::new()
        // Auth & Users & Roles
        .route("/auth/login", post(auth_handlers::login))
        .route("/auth/logout", post(auth_handlers::logout))
        .route("/auth/me", get(auth_handlers::me))
        .route(
            "/users",
            get(auth_handlers::list_users).post(auth_handlers::create_user),
        )
        .route("/users/{id}", put(auth_handlers::update_user))
        .route("/roles", get(auth_handlers::list_roles))
        // Overview
        .route("/overview", get(operations_handlers::get_overview))
        // Configurations
        .route(
            "/configurations",
            get(config_handlers::list_configurations).post(config_handlers::create_configuration),
        )
        .route(
            "/configurations/{id}",
            put(config_handlers::update_configuration)
                .delete(config_handlers::delete_configuration),
        )
        // Profiles
        .route(
            "/configuration-profiles",
            get(config_handlers::list_profiles).post(config_handlers::create_profile),
        )
        .route(
            "/configuration-profiles/{id}",
            put(config_handlers::update_profile),
        )
        .route(
            "/configuration-profiles/{id}/publish",
            post(config_handlers::publish_profile),
        )
        .route(
            "/configuration-profiles/{id}/duplicate",
            post(config_handlers::duplicate_profile),
        )
        // Revisions & Rollback
        .route("/revisions", get(config_handlers::list_revisions))
        .route("/revisions/diff", get(config_handlers::diff_revisions))
        .route(
            "/revisions/{id}/rollback",
            post(config_handlers::rollback_revision),
        )
        // Devices & Groups
        .route(
            "/devices",
            get(device_handlers::list_devices).post(device_handlers::create_device),
        )
        .route(
            "/devices/{id}",
            get(device_handlers::get_device_detail)
                .put(device_handlers::update_device)
                .delete(device_handlers::delete_device),
        )
        .route(
            "/device-groups",
            get(device_handlers::list_groups).post(device_handlers::create_group),
        )
        .route(
            "/device-groups/{id}",
            put(device_handlers::update_group).delete(device_handlers::delete_group),
        )
        // Assignments & Deployments
        .route(
            "/assignments",
            get(deployment_handlers::list_assignments).post(deployment_handlers::create_assignment),
        )
        .route(
            "/assignments/{id}",
            delete(deployment_handlers::delete_assignment),
        )
        .route(
            "/assignments/preview",
            post(deployment_handlers::preview_assignment_handler),
        )
        .route(
            "/deployments",
            get(deployment_handlers::list_deployments).post(deployment_handlers::create_deployment),
        )
        .route(
            "/deployments/{id}",
            get(deployment_handlers::get_deployment_detail),
        )
        // Operations
        .route(
            "/application-versions",
            get(operations_handlers::list_app_versions)
                .post(operations_handlers::create_app_version),
        )
        .route(
            "/commands",
            get(operations_handlers::list_commands).post(operations_handlers::execute_command),
        )
        .route("/audit-logs", get(operations_handlers::list_audit_logs))
        .route("/settings", get(operations_handlers::list_settings))
        .route("/settings/{key}", put(operations_handlers::update_setting))
        // Simulator & MQTT Monitor
        .route(
            "/simulator/generate",
            post(operations_handlers::sim_generate_devices),
        )
        .route(
            "/simulator/event",
            post(operations_handlers::sim_trigger_event),
        )
        .route(
            "/simulator/settings",
            get(operations_handlers::sim_get_settings)
                .put(operations_handlers::sim_update_settings),
        )
        .route(
            "/mqtt-monitor",
            get(operations_handlers::get_mqtt_monitor)
                .put(operations_handlers::update_mqtt_monitor_topic)
                .delete(operations_handlers::clear_mqtt_monitor),
        )
        .route(
            "/mqtt-monitor/publish",
            post(operations_handlers::publish_mqtt_monitor_test),
        )
        // System Health & SSE
        .route("/system/health", get(operations_handlers::system_health))
        .route("/events", get(sse_events))
        // Future Android Device API Contract
        .route(
            "/device/register",
            post(device_handlers::device_api_register),
        )
        .route(
            "/device/config/desired",
            get(device_handlers::device_api_desired_config),
        )
        .route("/device/config/ack", post(device_handlers::device_api_ack))
        .route(
            "/device/heartbeat",
            post(device_handlers::device_api_heartbeat),
        );

    Router::new()
        .nest("/api/v1", api_v1)
        .merge(SwaggerUi::new("/docs").url("/api-docs/openapi.json", ApiDoc::openapi()))
        .layer(cors)
        .layer(PropagateRequestIdLayer::x_request_id())
        .layer(SetRequestIdLayer::x_request_id(MakeRequestUuid))
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}
