use axum::{
    body::Body,
    http::{header, Request, StatusCode},
};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tower::ServiceExt;

use remote_config_server::{
    application::{
        config_service::validate_config_value,
        deployment_service::{
            create_and_dispatch_deployment, process_device_ack, AckInput, CreateDeploymentInput,
        },
        resolution_service::resolve_device_config,
    },
    config::{AppConfig, AppMode},
    create_app_state,
    domain::{
        assignment::{AssignmentTargetType, ConfigAssignment},
        config::{ConfigDataType, ConfigDefinition, RiskLevel},
        deployment::PerDeviceStatus,
        device::{ConnectionStatus, Device, SyncStatus},
    },
    http::build_router,
    transport::{
        mqtt_transport::{MqttTransport, MANUAL_TEST_TOPIC},
        MessagingTransport, TransportConnectionState,
    },
};

#[tokio::test]
#[ignore = "requires the configured MQTT broker"]
async fn mqtt_manual_topic_is_visible_in_monitor() {
    const SELECTED_TOPIC: &str = "nodara/test/dashboard-dynamic-test";
    let _ = dotenvy::dotenv_override();
    let config = AppConfig::from_env().unwrap();
    let host = config.mqtt_host.clone().expect("MQTT_HOST");
    let transport = MqttTransport::connect(
        format!("{}-monitor-test", config.mqtt_client_id),
        host.clone(),
        config.mqtt_port,
        config.mqtt_username.clone(),
        config.mqtt_password.clone(),
        config.mqtt_tls_enabled,
        config.mqtt_allow_insecure_dev_config,
        MANUAL_TEST_TOPIC.to_string(),
        None,
    );
    for _ in 0..30 {
        if transport.stats().await.state == TransportConnectionState::Connected {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    assert_eq!(
        transport.stats().await.state,
        TransportConnectionState::Connected
    );
    transport
        .set_monitor_topic(SELECTED_TOPIC.to_string())
        .await
        .unwrap();
    assert_eq!(
        transport.monitor_topic().await.as_deref(),
        Some(SELECTED_TOPIC)
    );
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;

    let mut opts = rumqttc::MqttOptions::new(
        format!("{}-publisher-test", config.mqtt_client_id),
        host,
        config.mqtt_port,
    );
    opts.set_keep_alive(std::time::Duration::from_secs(15));
    opts.set_credentials(config.mqtt_username.unwrap(), config.mqtt_password.unwrap());
    let (publisher, mut eventloop) = rumqttc::AsyncClient::new(opts, 10);
    let poller = tokio::spawn(async move {
        loop {
            if eventloop.poll().await.is_err() {
                break;
            }
        }
    });
    publisher
        .publish(
            SELECTED_TOPIC,
            rumqttc::QoS::AtMostOnce,
            false,
            br#"{"message":"PC ke dashboard","token":"sample-value"}"#,
        )
        .await
        .unwrap();
    let mut found = false;
    for _ in 0..40 {
        let messages = transport
            .list_messages(None, Some(SELECTED_TOPIC.into()), None, None, 10)
            .await;
        if let Some(message) = messages.first() {
            assert_eq!(message.ack_status, "RECEIVED_MQTT");
            assert_eq!(message.sanitized_payload["token"], "[REDACTED]");
            found = true;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    poller.abort();
    assert!(found, "manual MQTT message was not recorded");
}

fn test_config() -> AppConfig {
    AppConfig {
        app_name: "Test Fleet Platform".to_string(),
        app_env: "development".to_string(),
        app_mode: AppMode::Mock,
        http_host: "127.0.0.1".to_string(),
        http_port: 8080,
        cors_origin: "http://localhost:5173".to_string(),
        session_secret: "test-session-secret-32-chars-minimum".to_string(),
        cookie_secure: false,
        mock_auth_enabled: true,
        database_driver: "mysql".to_string(),
        database_url: None,
        database_max_connections: 5,
        mqtt_enabled: false,
        mqtt_host: None,
        mqtt_port: 8883,
        mqtt_client_id: "test-client".to_string(),
        mqtt_username: None,
        mqtt_password: None,
        mqtt_tls_enabled: true,
        mqtt_allow_insecure_dev_config: false,
        simulator_default_delay_ms: 0,
        simulator_default_failure_rate: 0.0,
    }
}

#[test]
fn unit_config_validation_and_sensitive_protection() {
    let now = chrono::Utc::now();
    let sensitive_def = ConfigDefinition {
        id: "1".to_string(),
        key: "token_centrifugo".to_string(),
        display_name: "Token".to_string(),
        description: "".to_string(),
        category: "Security".to_string(),
        data_type: ConfigDataType::String,
        default_value: json!("[PROTECTED_CREDENTIAL_REF:centrifugo_token]"),
        validation_rules: json!({}),
        is_required: false,
        is_sensitive: true,
        requires_restart: true,
        risk_level: RiskLevel::Critical,
        min_app_version_code: None,
        is_active: true,
        version: 1,
        created_by: "sys".to_string(),
        updated_by: "sys".to_string(),
        created_at: now,
        updated_at: now,
    };

    // Plaintext secret must be rejected
    assert!(validate_config_value(&sensitive_def, &json!("raw-jwt-secret")).is_err());
    // Protected reference is accepted
    assert!(validate_config_value(
        &sensitive_def,
        &json!("[PROTECTED_CREDENTIAL_REF:centrifugo_token]")
    )
    .is_ok());

    let int_def = ConfigDefinition {
        id: "2".to_string(),
        key: "time_startup_app".to_string(),
        display_name: "Startup".to_string(),
        description: "".to_string(),
        category: "Runtime".to_string(),
        data_type: ConfigDataType::Integer,
        default_value: json!(60000),
        validation_rules: json!({ "min": 1000, "max": 600000 }),
        is_required: true,
        is_sensitive: false,
        requires_restart: true,
        risk_level: RiskLevel::Medium,
        min_app_version_code: None,
        is_active: true,
        version: 1,
        created_by: "sys".to_string(),
        updated_by: "sys".to_string(),
        created_at: now,
        updated_at: now,
    };
    assert!(validate_config_value(&int_def, &json!(500)).is_err());
    assert!(validate_config_value(&int_def, &json!(30000)).is_ok());
}

#[test]
fn unit_resolution_priority_and_conflict_detection() {
    let now = chrono::Utc::now();
    let device = Device {
        id: "d1".to_string(),
        device_id: "dev-01".to_string(),
        name: "Dev 01".to_string(),
        model: "M1".to_string(),
        manufacturer: "Co".to_string(),
        android_version: "13".to_string(),
        app_version: "1.4.7".to_string(),
        app_version_code: 6,
        location: "JKT".to_string(),
        ip_address: None,
        tags: vec![],
        group_ids: vec!["grp-a".to_string(), "grp-b".to_string()],
        connection_status: ConnectionStatus::Online,
        sync_status: SyncStatus::InSync,
        desired_version: 1,
        reported_version: 1,
        last_seen_at: None,
        last_config_sync_at: None,
        is_active: true,
        is_simulated: true,
        registered_at: now,
        updated_at: now,
    };

    let defs = vec![ConfigDefinition {
        id: "c1".to_string(),
        key: "is_auto_restart".to_string(),
        display_name: "Auto Restart".to_string(),
        description: "".to_string(),
        category: "Runtime".to_string(),
        data_type: ConfigDataType::Boolean,
        default_value: json!(false),
        validation_rules: json!({}),
        is_required: false,
        is_sensitive: false,
        requires_restart: false,
        risk_level: RiskLevel::Low,
        min_app_version_code: None,
        is_active: true,
        version: 1,
        created_by: "sys".to_string(),
        updated_by: "sys".to_string(),
        created_at: now,
        updated_at: now,
    }];

    // Conflicting group assignments at same priority 50
    let mut val_true = serde_json::Map::new();
    val_true.insert("is_auto_restart".to_string(), json!(true));
    let mut val_false = serde_json::Map::new();
    val_false.insert("is_auto_restart".to_string(), json!(false));

    let asgs = vec![
        ConfigAssignment {
            id: "a1".to_string(),
            name: "Group A".to_string(),
            description: "".to_string(),
            target_type: AssignmentTargetType::DeviceGroup,
            target_ids: vec!["grp-a".to_string()],
            profile_id: None,
            config_values: val_true.clone(),
            priority: 50,
            is_active: true,
            created_by: "admin".to_string(),
            created_at: now,
            updated_at: now,
        },
        ConfigAssignment {
            id: "a2".to_string(),
            name: "Group B".to_string(),
            description: "".to_string(),
            target_type: AssignmentTargetType::DeviceGroup,
            target_ids: vec!["grp-b".to_string()],
            profile_id: None,
            config_values: val_false,
            priority: 50,
            is_active: true,
            created_by: "admin".to_string(),
            created_at: now,
            updated_at: now,
        },
    ];

    let (_resolved, conflicts) = resolve_device_config(&device, &defs, &asgs);
    assert_eq!(
        conflicts.len(),
        1,
        "Same-priority differing group values must raise conflict"
    );

    // Device override wins over group
    let mut asgs_with_override = asgs.clone();
    asgs_with_override[1].priority = 40; // resolve group conflict
    asgs_with_override.push(ConfigAssignment {
        id: "a3".to_string(),
        name: "Device Override".to_string(),
        description: "".to_string(),
        target_type: AssignmentTargetType::SingleDevice,
        target_ids: vec!["dev-01".to_string()],
        profile_id: None,
        config_values: val_true,
        priority: 10,
        is_active: true,
        created_by: "admin".to_string(),
        created_at: now,
        updated_at: now,
    });

    let (resolved2, conflicts2) = resolve_device_config(&device, &defs, &asgs_with_override);
    assert!(conflicts2.is_empty());
    assert_eq!(resolved2[0].value, json!(true));
}

async fn json_body(res: axum::response::Response) -> Value {
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    serde_json::from_slice(&bytes).unwrap()
}

#[tokio::test]
async fn device_api_rejects_unprovisioned_token() {
    let state = create_app_state(test_config()).await.unwrap();
    let response = build_router(state)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/device/heartbeat")
                .header("x-device-id", "physical-player-1")
                .header("x-device-token", "any-nonempty-token")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn monitor_publish_requires_configuration_permission_and_live_transport() {
    let app = build_router(create_app_state(test_config()).await.unwrap());
    for (email, password, expected) in [
        (
            "viewer@fleet.local",
            "MockViewer#2026!",
            StatusCode::FORBIDDEN,
        ),
        (
            "admin@fleet.local",
            "MockAdmin#2026!",
            StatusCode::SERVICE_UNAVAILABLE,
        ),
    ] {
        let login = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/auth/login")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        json!({ "email": email, "password": password }).to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(login.status(), StatusCode::OK);
        let token = json_body(login).await["data"]["token"]
            .as_str()
            .unwrap()
            .to_string();
        let response = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/mqtt-monitor/publish")
                    .header(header::AUTHORIZATION, format!("Bearer {token}"))
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(r#"{"message":"halo dari API"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), expected);
    }
}

#[tokio::test]
async fn device_assignment_is_included_in_desired_snapshot() {
    let state = create_app_state(test_config()).await.unwrap();
    let now = chrono::Utc::now();
    state
        .repos
        .assignments
        .create_assignment(ConfigAssignment {
            id: "asg-physical-flow-test".into(),
            name: "Only player one".into(),
            description: String::new(),
            target_type: AssignmentTargetType::SingleDevice,
            target_ids: vec!["mock-device-001".into()],
            profile_id: None,
            config_values: serde_json::Map::from_iter([("is_auto_restart".into(), json!(true))]),
            priority: 50,
            is_active: true,
            created_by: "test".into(),
            created_at: now,
            updated_at: now,
        })
        .await
        .unwrap();
    create_and_dispatch_deployment(
        &state,
        CreateDeploymentInput {
            idempotency_key: "assignment-snapshot-test".into(),
            target_type: AssignmentTargetType::SingleDevice,
            target_ids: vec!["mock-device-001".into()],
            profile_id: None,
            config_values: serde_json::Map::new(),
            change_reason: "Verify assigned config".into(),
            actor_id: "test".into(),
            actor_email: "test@example.invalid".into(),
            actor_role: "SUPER_ADMIN".into(),
        },
    )
    .await
    .unwrap();
    let desired = state
        .repos
        .devices
        .get_desired_config("mock-device-001")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(desired.config_snapshot["is_auto_restart"], json!(true));
    assert_eq!(
        desired.checksum,
        remote_config_server::shared::compute_sha256_json(&desired.config_snapshot)
    );
}

#[tokio::test]
async fn sensitive_deployment_value_is_encrypted_at_rest() {
    std::env::set_var("CONFIG_SECRET_KEY_HEX", "22".repeat(32));
    let state = create_app_state(test_config()).await.unwrap();
    let mut values = serde_json::Map::new();
    values.insert("token_centrifugo".into(), json!("lab-token-only"));
    create_and_dispatch_deployment(
        &state,
        CreateDeploymentInput {
            idempotency_key: "encrypted-secret-test".into(),
            target_type: AssignmentTargetType::SingleDevice,
            target_ids: vec!["mock-device-001".into()],
            profile_id: None,
            config_values: values,
            change_reason: "Verify encrypted storage".into(),
            actor_id: "test".into(),
            actor_email: "test@example.invalid".into(),
            actor_role: "SUPER_ADMIN".into(),
        },
    )
    .await
    .unwrap();
    let desired = state
        .repos
        .devices
        .get_desired_config("mock-device-001")
        .await
        .unwrap()
        .unwrap();
    let stored = desired.config_snapshot["token_centrifugo"]
        .as_str()
        .unwrap();
    assert!(stored.starts_with("[NODARA_ENC_V1:"));
    assert!(!stored.contains("lab-token-only"));
    let definitions = state.repos.configs.all_active_definitions().await.unwrap();
    let plain = remote_config_server::application::secret_crypto::reveal_snapshot(
        &desired.config_snapshot,
        &definitions,
    )
    .unwrap();
    assert_eq!(plain["token_centrifugo"], "lab-token-only");
    assert_eq!(
        desired.checksum,
        remote_config_server::shared::compute_sha256_json(&plain)
    );
    std::env::remove_var("CONFIG_SECRET_KEY_HEX");
}

#[tokio::test]
async fn mqtt_ack_must_match_deployment_version_and_desired_checksum() {
    let state = create_app_state(test_config()).await.unwrap();
    let deployment = create_and_dispatch_deployment(
        &state,
        CreateDeploymentInput {
            idempotency_key: "ack-validation-test".into(),
            target_type: AssignmentTargetType::SingleDevice,
            target_ids: vec!["mock-device-001".into()],
            profile_id: None,
            config_values: serde_json::Map::new(),
            change_reason: "Validate ACK".into(),
            actor_id: "test".into(),
            actor_email: "test@example.invalid".into(),
            actor_role: "SUPER_ADMIN".into(),
        },
    )
    .await
    .unwrap();
    let targets = state
        .repos
        .deployments
        .list_deployment_targets(&deployment.id, &Default::default())
        .await
        .unwrap();
    let correlation_id = targets.items[0].correlation_id.clone();
    let desired = state
        .repos
        .devices
        .get_desired_config("mock-device-001")
        .await
        .unwrap()
        .unwrap();
    let ack = AckInput {
        device_id: "mock-device-001".into(),
        correlation_id,
        version_number: deployment.version_number + 1,
        status: PerDeviceStatus::Applied,
        checksum: desired.checksum.clone(),
        error_message: None,
        simulated: true,
    };
    assert!(process_device_ack(&state, ack).await.is_err());
    let valid_version_bad_checksum = AckInput {
        device_id: "mock-device-001".into(),
        correlation_id: targets.items[0].correlation_id.clone(),
        version_number: deployment.version_number,
        status: PerDeviceStatus::Applied,
        checksum: "bad-checksum".into(),
        error_message: None,
        simulated: true,
    };
    process_device_ack(&state, valid_version_bad_checksum)
        .await
        .unwrap();
    let target = state
        .repos
        .deployments
        .get_target_by_correlation(&targets.items[0].correlation_id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(target.status, PerDeviceStatus::Failed);
}

#[tokio::test]
async fn integration_end_to_end_deployment_ack_and_rbac() {
    let state = create_app_state(test_config()).await.unwrap();
    let app = build_router(state.clone());

    // 1. Login as Viewer and verify forbidden on write
    let viewer_login = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/auth/login")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    r#"{"email":"viewer@fleet.local","password":"MockViewer#2026!"}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(viewer_login.status(), StatusCode::OK);
    let viewer_json = json_body(viewer_login).await;
    let viewer_token = viewer_json["data"]["token"].as_str().unwrap().to_string();

    let forbidden_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/deployments")
                .header(header::AUTHORIZATION, format!("Bearer {}", viewer_token))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(r#"{"target_type":"ALL_DEVICES","target_ids":[],"config_values":{"is_auto_restart":true},"change_reason":"test"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(forbidden_res.status(), StatusCode::FORBIDDEN);

    // 2. Login as Admin
    let admin_login = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/auth/login")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    r#"{"email":"admin@fleet.local","password":"MockAdmin#2026!"}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(admin_login.status(), StatusCode::OK);
    let admin_json = json_body(admin_login).await;
    let admin_token = admin_json["data"]["token"].as_str().unwrap().to_string();

    // 3. Deploy to single device with idempotency key
    let dep_req = json!({
        "idempotency_key": "idem-test-001",
        "target_type": "SINGLE_DEVICE",
        "target_ids": ["mock-device-001"],
        "config_values": { "is_auto_restart": true, "time_startup_app": 35000 },
        "change_reason": "Integration test rollout"
    });

    let dep_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/deployments")
                .header(header::AUTHORIZATION, format!("Bearer {}", admin_token))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(dep_req.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(dep_res.status(), StatusCode::OK);
    let dep_json = json_body(dep_res).await;
    let dep_id = dep_json["data"]["id"].as_str().unwrap().to_string();
    let version_num = dep_json["data"]["version_number"].as_i64().unwrap();

    // Repeat with same idempotency key returns same deployment ID
    let dep_res_2 = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/deployments")
                .header(header::AUTHORIZATION, format!("Bearer {}", admin_token))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(dep_req.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let dep_json_2 = json_body(dep_res_2).await;
    assert_eq!(dep_json_2["data"]["id"].as_str().unwrap(), dep_id);

    // 4. Simulate device APPLIED acknowledgment
    let sim_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/simulator/event")
                .header(header::AUTHORIZATION, format!("Bearer {}", admin_token))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    r#"{"device_id":"mock-device-001","action":"CONFIG_APPLIED"}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(sim_res.status(), StatusCode::OK);

    // 5. Verify deployment is COMPLETED and device is IN_SYNC
    let detail_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("GET")
                .uri(format!("/api/v1/deployments/{}", dep_id))
                .header(header::AUTHORIZATION, format!("Bearer {}", admin_token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let detail_json = json_body(detail_res).await;
    assert_eq!(
        detail_json["data"]["deployment"]["status"]
            .as_str()
            .unwrap(),
        "COMPLETED"
    );

    // 6. Unknown correlation cannot overwrite the reported version.
    assert!(process_device_ack(
        &state,
        AckInput {
            device_id: "mock-device-001".to_string(),
            correlation_id: "stale-corr".to_string(),
            version_number: version_num - 1,
            status: PerDeviceStatus::Applied,
            checksum: "any".to_string(),
            error_message: None,
            simulated: true,
        },
    )
    .await
    .is_err());

    let dev = state
        .repos
        .devices
        .get_device("mock-device-001")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(dev.reported_version, version_num);
}
