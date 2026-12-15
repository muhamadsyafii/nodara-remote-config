use argon2::{
    password_hash::{rand_core::OsRng, PasswordHasher, SaltString},
    Argon2,
};
use async_trait::async_trait;
use chrono::{Duration, Utc};
use serde_json::json;
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use tokio::sync::RwLock;
use uuid::Uuid;

use crate::domain::{
    assignment::{AssignmentTargetType, ConfigAssignment},
    auth::{AuthSession, RoleName, User},
    config::{
        compute_snapshot_diff, ConfigDataType, ConfigDefinition, ConfigProfile, ConfigRevision,
        ProfileStatus, RiskLevel,
    },
    deployment::{Deployment, DeploymentEvent, DeploymentTarget, OutboxEvent, PerDeviceStatus},
    device::{
        ConnectionStatus, Device, DeviceActivityEntry, DeviceConfigDesired, DeviceConfigReported,
        DeviceGroup, GroupType, SyncStatus,
    },
    operations::{
        ApplicationVersion, AuditLog, CommandStatus, DeploymentTrendPoint, DistributionPoint,
        OverviewMetrics, RemoteCommand, SimulatorSettings, SystemSetting, TrendPoint,
    },
};
use crate::repositories::{
    AssignmentRepository, AuditRepository, ConfigurationRepository, DeploymentRepository,
    DeviceRepository, OperationsRepository, ProfileRepository, Repositories, UserRepository,
};
use crate::shared::{compute_sha256_json, AppError, PaginatedResponse, PaginationQuery};

fn hash_password_dev(password: &str) -> String {
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map(|h| h.to_string())
        .unwrap_or_default()
}

pub struct InMemoryData {
    pub users: BTreeMap<String, User>,
    pub sessions: HashMap<String, AuthSession>,
    pub definitions: BTreeMap<String, ConfigDefinition>,
    pub profiles: BTreeMap<String, ConfigProfile>,
    pub revisions: BTreeMap<String, ConfigRevision>,
    pub revision_counter: i64,
    pub devices: BTreeMap<String, Device>,
    pub groups: BTreeMap<String, DeviceGroup>,
    pub desired_configs: HashMap<String, DeviceConfigDesired>,
    pub reported_configs: HashMap<String, DeviceConfigReported>,
    pub device_activities: HashMap<String, Vec<DeviceActivityEntry>>,
    pub assignments: BTreeMap<String, ConfigAssignment>,
    pub deployments: BTreeMap<String, Deployment>,
    pub deployment_targets: BTreeMap<String, DeploymentTarget>,
    pub deployment_events: HashMap<String, Vec<DeploymentEvent>>,
    pub outbox_events: BTreeMap<String, OutboxEvent>,
    pub audit_logs: Vec<AuditLog>,
    pub app_versions: BTreeMap<String, ApplicationVersion>,
    pub commands: BTreeMap<String, RemoteCommand>,
    pub settings: BTreeMap<String, SystemSetting>,
    pub simulator_settings: SimulatorSettings,
}

#[derive(Clone)]
pub struct InMemoryStore {
    pub data: Arc<RwLock<InMemoryData>>,
}

impl InMemoryStore {
    pub fn new(default_delay_ms: u64, default_failure_rate: f64) -> Self {
        let now = Utc::now();

        // 1. Seed Users (Mock Mode only)
        let mut users = BTreeMap::new();
        let seed_users = vec![
            (
                "usr-superadmin",
                "superadmin@fleet.local",
                "Super Administrator",
                RoleName::SuperAdmin,
                "MockAdmin#2026!",
            ),
            (
                "usr-admin",
                "admin@fleet.local",
                "Fleet Administrator",
                RoleName::Admin,
                "MockAdmin#2026!",
            ),
            (
                "usr-operator",
                "operator@fleet.local",
                "Fleet Operator",
                RoleName::Operator,
                "MockOperator#2026!",
            ),
            (
                "usr-viewer",
                "viewer@fleet.local",
                "Audit Viewer",
                RoleName::Viewer,
                "MockViewer#2026!",
            ),
        ];
        for (id, email, name, role, pass) in seed_users {
            users.insert(
                id.to_string(),
                User {
                    id: id.to_string(),
                    email: email.to_string(),
                    display_name: name.to_string(),
                    password_hash: hash_password_dev(pass),
                    role,
                    is_active: true,
                    created_at: now - Duration::days(10),
                    updated_at: now - Duration::days(1),
                },
            );
        }

        // 2. Seed 12 Configuration Definitions from existing JSON registry (sanitized)
        let mut definitions = BTreeMap::new();
        let defs_seed = vec![
            (
                "cfg-is_telegram_bot",
                "is_telegram_bot",
                "Telegram Bot Reporting",
                "Enable or disable automated Telegram bot alert reporting from player.",
                "Telemetry & Alerts",
                ConfigDataType::Boolean,
                json!(false),
                json!({}),
                false,
                false,
                false,
                RiskLevel::Low,
                Some(1),
            ),
            (
                "cfg-remote_certificate",
                "remote_certificate",
                "Remote SSL Pinning Certificate",
                "Sanitized SSL pinning configuration for portal, staging, and API hosts.",
                "Security",
                ConfigDataType::JsonObject,
                json!({
                    "is_ssl_pinning": true,
                    "certificates": {
                        "portal": { "name": "portal", "host": "https://portal.example.com", "pin": "sha256/REDACTED_PIN_PORTAL=" },
                        "dev_api": { "name": "devApi", "host": "https://dev-api.example.com", "pin": "sha256/REDACTED_PIN_DEV=" },
                        "staging": { "name": "staging", "host": "https://staging.example.com", "pin": "sha256/REDACTED_PIN_STAGING=" }
                    }
                }),
                json!({ "requiredKeys": ["is_ssl_pinning", "certificates"] }),
                true,
                false,
                true,
                RiskLevel::Critical,
                Some(4),
            ),
            (
                "cfg-remote_version",
                "remote_version",
                "Remote Application Version Metadata",
                "Target Android Player APK version metadata and download endpoints.",
                "Application Update",
                ConfigDataType::JsonObject,
                json!({
                    "versionName": "1.4.7",
                    "versionCode": 6,
                    "latestApkUrl": "https://portal.example.com/releases/Player-1.4.7.apk",
                    "apkEsFiles": "https://portal.example.com/releases/FileExplorer.apk"
                }),
                json!({ "requiredKeys": ["versionName", "versionCode", "latestApkUrl"] }),
                true,
                false,
                false,
                RiskLevel::High,
                Some(1),
            ),
            (
                "cfg-time_startup_app",
                "time_startup_app",
                "Application Startup Delay (ms)",
                "Delay in milliseconds before the Android player launches after device boot.",
                "Runtime",
                ConfigDataType::Integer,
                json!(60000),
                json!({ "min": 0, "max": 600000 }),
                true,
                false,
                true,
                RiskLevel::Medium,
                Some(1),
            ),
            (
                "cfg-token_centrifugo",
                "token_centrifugo",
                "Messaging Transport Credential Reference",
                "Protected credential reference for realtime messaging transport. Plaintext value is never exposed via API.",
                "Security",
                ConfigDataType::String,
                json!("[PROTECTED_CREDENTIAL_REF:centrifugo_token]"),
                json!({ "protected": true }),
                false,
                true,
                true,
                RiskLevel::Critical,
                Some(1),
            ),
            (
                "cfg-url_speed_test",
                "url_speed_test",
                "Speed Test Endpoint URL",
                "URL used by Android device diagnostics to measure network bandwidth.",
                "Network",
                ConfigDataType::Url,
                json!("https://pcmag.speedtestcustom.com/"),
                json!({ "scheme": ["https", "http"] }),
                false,
                false,
                false,
                RiskLevel::Low,
                Some(1),
            ),
            (
                "cfg-is_auto_restart",
                "is_auto_restart",
                "Auto Restart on Failure",
                "Automatically restart the player service if a fatal playback error occurs.",
                "Runtime",
                ConfigDataType::Boolean,
                json!(false),
                json!({}),
                false,
                false,
                false,
                RiskLevel::Medium,
                Some(1),
            ),
            (
                "cfg-trigger_url",
                "trigger_url",
                "Realtime Trigger Endpoint",
                "WebSocket/WSS endpoint metadata for legacy trigger compatibility.",
                "Network",
                ConfigDataType::Url,
                json!("wss://ws.example.com/connection/websocket"),
                json!({ "scheme": ["wss", "ws"] }),
                false,
                false,
                true,
                RiskLevel::High,
                Some(1),
            ),
            (
                "cfg-is_nexu_config",
                "is_nexu_config",
                "Legacy Config Mode Flag",
                "Backward-compatible feature flag preserved from existing Firebase Remote Config schema.",
                "Feature Flags",
                ConfigDataType::Boolean,
                json!(false),
                json!({}),
                false,
                false,
                false,
                RiskLevel::Low,
                Some(1),
            ),
            (
                "cfg-is_api_error_log",
                "is_api_error_log",
                "API Error Logging",
                "Enable verbose API error logging on Android devices for diagnostics.",
                "Telemetry & Alerts",
                ConfigDataType::Boolean,
                json!(false),
                json!({}),
                false,
                false,
                false,
                RiskLevel::Low,
                Some(1),
            ),
            (
                "cfg-is_es_file_install",
                "is_es_file_install",
                "File Explorer Helper Install",
                "Allow remote installation trigger for auxiliary file explorer utility.",
                "Application Update",
                ConfigDataType::Boolean,
                json!(false),
                json!({}),
                false,
                false,
                false,
                RiskLevel::High,
                Some(1),
            ),
            (
                "cfg-is_check_update_apps",
                "is_check_update_apps",
                "Check Application Updates",
                "Periodically check remote_version metadata for available APK updates.",
                "Application Update",
                ConfigDataType::Boolean,
                json!(false),
                json!({}),
                false,
                false,
                false,
                RiskLevel::Medium,
                Some(1),
            ),
        ];

        let mut default_snapshot_map = serde_json::Map::new();
        for (
            id,
            key,
            display_name,
            description,
            category,
            data_type,
            default_value,
            validation_rules,
            is_required,
            is_sensitive,
            requires_restart,
            risk_level,
            min_app_version_code,
        ) in defs_seed
        {
            if !is_sensitive {
                default_snapshot_map.insert(key.to_string(), default_value.clone());
            }
            definitions.insert(
                id.to_string(),
                ConfigDefinition {
                    id: id.to_string(),
                    key: key.to_string(),
                    display_name: display_name.to_string(),
                    description: description.to_string(),
                    category: category.to_string(),
                    data_type,
                    default_value,
                    validation_rules,
                    is_required,
                    is_sensitive,
                    requires_restart,
                    risk_level,
                    min_app_version_code,
                    is_active: true,
                    version: 1,
                    created_by: "system@fleet.local".to_string(),
                    updated_by: "system@fleet.local".to_string(),
                    created_at: now - Duration::days(7),
                    updated_at: now - Duration::days(1),
                },
            );
        }

        // 3. Seed Configuration Profiles
        let mut profiles = BTreeMap::new();
        let mut prod_vals = default_snapshot_map.clone();
        prod_vals.insert("is_auto_restart".to_string(), json!(true));
        prod_vals.insert("is_check_update_apps".to_string(), json!(true));
        prod_vals.insert("time_startup_app".to_string(), json!(45000));

        let mut staging_vals = default_snapshot_map.clone();
        staging_vals.insert("is_api_error_log".to_string(), json!(true));
        staging_vals.insert("is_telegram_bot".to_string(), json!(true));
        staging_vals.insert("time_startup_app".to_string(), json!(15000));

        let mut debug_vals = serde_json::Map::new();
        debug_vals.insert("is_api_error_log".to_string(), json!(true));
        debug_vals.insert("time_startup_app".to_string(), json!(5000));

        let mut maint_vals = serde_json::Map::new();
        maint_vals.insert("is_auto_restart".to_string(), json!(false));
        maint_vals.insert("is_check_update_apps".to_string(), json!(false));

        let profile_seeds = vec![
            (
                "prof-default",
                "Default Configuration",
                "Baseline configuration matching Android player defaults.",
                ProfileStatus::Published,
                1,
                default_snapshot_map.clone(),
            ),
            (
                "prof-prod",
                "Production Configuration",
                "Standard production fleet configuration with auto-restart enabled.",
                ProfileStatus::Published,
                2,
                prod_vals.clone(),
            ),
            (
                "prof-staging",
                "Staging Configuration",
                "Pre-release validation profile with verbose API error logging.",
                ProfileStatus::Published,
                1,
                staging_vals,
            ),
            (
                "prof-debug",
                "Debug Configuration",
                "Fast startup and verbose diagnostic logging for lab devices.",
                ProfileStatus::Draft,
                1,
                debug_vals,
            ),
            (
                "prof-maint",
                "Maintenance Configuration",
                "Safe mode configuration disabling auto-restart and updates.",
                ProfileStatus::Published,
                1,
                maint_vals,
            ),
        ];

        for (id, name, desc, status, rev, values) in profile_seeds {
            profiles.insert(
                id.to_string(),
                ConfigProfile {
                    id: id.to_string(),
                    name: name.to_string(),
                    description: desc.to_string(),
                    status,
                    current_revision: rev,
                    values,
                    created_by: "admin@fleet.local".to_string(),
                    updated_by: "admin@fleet.local".to_string(),
                    created_at: now - Duration::days(5),
                    updated_at: now - Duration::hours(12),
                },
            );
        }

        // 4. Seed Initial Revisions
        let mut revisions = BTreeMap::new();
        let rev1_snapshot = serde_json::Value::Object(default_snapshot_map.clone());
        let rev1 = ConfigRevision {
            id: "rev-0001".to_string(),
            profile_id: Some("prof-default".to_string()),
            version_number: 1,
            snapshot: rev1_snapshot.clone(),
            previous_revision_id: None,
            changed_parameters: compute_snapshot_diff(
                &serde_json::Map::new(),
                &default_snapshot_map,
            ),
            created_by: "system@fleet.local".to_string(),
            change_reason: "Initial baseline imported from sanitized configuration schema"
                .to_string(),
            deployment_target_summary: Some("All Devices".to_string()),
            checksum: compute_sha256_json(&rev1_snapshot),
            created_at: now - Duration::days(5),
        };
        let rev2_snapshot = serde_json::Value::Object(prod_vals.clone());
        let rev2 = ConfigRevision {
            id: "rev-0002".to_string(),
            profile_id: Some("prof-prod".to_string()),
            version_number: 2,
            snapshot: rev2_snapshot.clone(),
            previous_revision_id: Some("rev-0001".to_string()),
            changed_parameters: compute_snapshot_diff(&default_snapshot_map, &prod_vals),
            created_by: "admin@fleet.local".to_string(),
            change_reason: "Enable auto-restart and update checks for production fleet".to_string(),
            deployment_target_summary: Some("Group: Production Retail".to_string()),
            checksum: compute_sha256_json(&rev2_snapshot),
            created_at: now - Duration::days(2),
        };
        revisions.insert(rev1.id.clone(), rev1);
        revisions.insert(rev2.id.clone(), rev2);

        // 5. Seed Device Groups
        let mut groups = BTreeMap::new();
        groups.insert(
            "grp-retail-jkt".to_string(),
            DeviceGroup {
                id: "grp-retail-jkt".to_string(),
                name: "Retail Jakarta".to_string(),
                description: "Commercial signage displays in Greater Jakarta retail outlets."
                    .to_string(),
                group_type: GroupType::Location,
                member_device_ids: vec![
                    "mock-device-001".to_string(),
                    "mock-device-002".to_string(),
                    "mock-device-003".to_string(),
                ],
                created_by: "admin@fleet.local".to_string(),
                created_at: now - Duration::days(4),
                updated_at: now - Duration::hours(6),
            },
        );
        groups.insert(
            "grp-staging-lab".to_string(),
            DeviceGroup {
                id: "grp-staging-lab".to_string(),
                name: "Staging QA Lab".to_string(),
                description: "Internal QA test bench devices for pre-production rollout."
                    .to_string(),
                group_type: GroupType::Environment,
                member_device_ids: vec![
                    "mock-device-004".to_string(),
                    "mock-device-005".to_string(),
                ],
                created_by: "admin@fleet.local".to_string(),
                created_at: now - Duration::days(4),
                updated_at: now - Duration::hours(6),
            },
        );
        groups.insert(
            "grp-region-sby".to_string(),
            DeviceGroup {
                id: "grp-region-sby".to_string(),
                name: "Region East Java".to_string(),
                description: "Branch displays operating across East Java.".to_string(),
                group_type: GroupType::Region,
                member_device_ids: vec![
                    "mock-device-006".to_string(),
                    "mock-device-007".to_string(),
                    "mock-device-008".to_string(),
                ],
                created_by: "admin@fleet.local".to_string(),
                created_at: now - Duration::days(3),
                updated_at: now - Duration::hours(4),
            },
        );

        // 6. Seed Devices
        let mut devices = BTreeMap::new();
        let mut desired_configs = HashMap::new();
        let mut reported_configs = HashMap::new();
        let mut device_activities = HashMap::new();

        let seed_devices = vec![
            (
                "mock-device-001",
                "Lobby Display 01",
                "DS-4K-Pro",
                "SignageTech",
                "13",
                "1.4.7",
                6,
                "Jakarta Pusat",
                "grp-retail-jkt",
                ConnectionStatus::Online,
                SyncStatus::InSync,
                2,
                2,
            ),
            (
                "mock-device-002",
                "Checkout Kiosk 02",
                "DS-4K-Pro",
                "SignageTech",
                "13",
                "1.4.7",
                6,
                "Jakarta Selatan",
                "grp-retail-jkt",
                ConnectionStatus::Online,
                SyncStatus::OutOfSync,
                2,
                1,
            ),
            (
                "mock-device-003",
                "Entrance Totem 03",
                "AndroidBox-X2",
                "MediaCore",
                "12",
                "1.4.6",
                5,
                "Jakarta Barat",
                "grp-retail-jkt",
                ConnectionStatus::Offline,
                SyncStatus::Pending,
                2,
                1,
            ),
            (
                "mock-device-004",
                "QA Bench Alpha",
                "Pixel-Tablet-Sim",
                "Generic",
                "14",
                "1.4.7",
                6,
                "Lab Room A",
                "grp-staging-lab",
                ConnectionStatus::Online,
                SyncStatus::InSync,
                2,
                2,
            ),
            (
                "mock-device-005",
                "QA Bench Beta",
                "AndroidBox-X2",
                "MediaCore",
                "12",
                "1.4.5",
                4,
                "Lab Room B",
                "grp-staging-lab",
                ConnectionStatus::Online,
                SyncStatus::Failed,
                2,
                1,
            ),
            (
                "mock-device-006",
                "Surabaya Mall Main",
                "DS-4K-Pro",
                "SignageTech",
                "13",
                "1.4.7",
                6,
                "Surabaya",
                "grp-region-sby",
                ConnectionStatus::Online,
                SyncStatus::InSync,
                2,
                2,
            ),
            (
                "mock-device-007",
                "Malang Branch 01",
                "AndroidBox-X2",
                "MediaCore",
                "11",
                "1.4.6",
                5,
                "Malang",
                "grp-region-sby",
                ConnectionStatus::Offline,
                SyncStatus::OutOfSync,
                2,
                1,
            ),
            (
                "mock-device-008",
                "Sidoarjo Counter",
                "DS-4K-Pro",
                "SignageTech",
                "13",
                "1.4.7",
                6,
                "Sidoarjo",
                "grp-region-sby",
                ConnectionStatus::Unknown,
                SyncStatus::Unknown,
                1,
                0,
            ),
        ];

        for (
            idx,
            (
                dev_id,
                name,
                model,
                mfg,
                android_v,
                app_v,
                app_code,
                loc,
                grp,
                conn,
                sync,
                des_v,
                rep_v,
            ),
        ) in seed_devices.into_iter().enumerate()
        {
            let desired_snap = if des_v == 2 {
                rev2_snapshot.clone()
            } else {
                rev1_snapshot.clone()
            };
            let reported_snap = if rep_v == 2 {
                rev2_snapshot.clone()
            } else {
                rev1_snapshot.clone()
            };

            devices.insert(
                dev_id.to_string(),
                Device {
                    id: format!("dev-uuid-{}", idx + 1),
                    device_id: dev_id.to_string(),
                    name: name.to_string(),
                    model: model.to_string(),
                    manufacturer: mfg.to_string(),
                    android_version: android_v.to_string(),
                    app_version: app_v.to_string(),
                    app_version_code: app_code,
                    location: loc.to_string(),
                    ip_address: Some(format!("10.20.1.{}", 10 + idx)),
                    tags: vec!["signage".to_string(), "mock".to_string()],
                    group_ids: vec![grp.to_string()],
                    connection_status: conn.clone(),
                    sync_status: sync.clone(),
                    desired_version: des_v,
                    reported_version: rep_v,
                    last_seen_at: if conn == ConnectionStatus::Online {
                        Some(now - Duration::seconds(15 + idx as i64 * 10))
                    } else if conn == ConnectionStatus::Offline {
                        Some(now - Duration::hours(3 + idx as i64))
                    } else {
                        None
                    },
                    last_config_sync_at: if rep_v > 0 {
                        Some(now - Duration::minutes(20 + idx as i64 * 5))
                    } else {
                        None
                    },
                    is_active: true,
                    is_simulated: true,
                    registered_at: now - Duration::days(3),
                    updated_at: now - Duration::minutes(5),
                },
            );

            desired_configs.insert(
                dev_id.to_string(),
                DeviceConfigDesired {
                    device_id: dev_id.to_string(),
                    revision_id: if des_v == 2 {
                        "rev-0002".to_string()
                    } else {
                        "rev-0001".to_string()
                    },
                    version_number: des_v,
                    config_snapshot: desired_snap.clone(),
                    checksum: compute_sha256_json(&desired_snap),
                    updated_at: now - Duration::hours(2),
                },
            );

            if rep_v > 0 {
                reported_configs.insert(
                    dev_id.to_string(),
                    DeviceConfigReported {
                        device_id: dev_id.to_string(),
                        version_number: rep_v,
                        config_snapshot: reported_snap.clone(),
                        checksum: compute_sha256_json(&reported_snap),
                        status: sync.clone(),
                        last_error: if sync == SyncStatus::Failed {
                            Some("Simulated validation error: checksum mismatch".to_string())
                        } else {
                            None
                        },
                        reported_at: now - Duration::minutes(15),
                    },
                );
            }

            device_activities.insert(
                dev_id.to_string(),
                vec![DeviceActivityEntry {
                    id: Uuid::new_v4().to_string(),
                    device_id: dev_id.to_string(),
                    event_type: "DEVICE_REGISTERED".to_string(),
                    message: format!("Simulated device {} initialized in Mock Mode", dev_id),
                    simulated: true,
                    created_at: now - Duration::days(3),
                }],
            );
        }

        // 7. Seed Assignments
        let mut assignments = BTreeMap::new();
        assignments.insert(
            "asg-global-default".to_string(),
            ConfigAssignment {
                id: "asg-global-default".to_string(),
                name: "Global Fleet Baseline".to_string(),
                description: "Baseline configuration applied across all registered devices."
                    .to_string(),
                target_type: AssignmentTargetType::AllDevices,
                target_ids: vec![],
                profile_id: Some("prof-default".to_string()),
                config_values: default_snapshot_map.clone(),
                priority: 10,
                is_active: true,
                created_by: "admin@fleet.local".to_string(),
                created_at: now - Duration::days(5),
                updated_at: now - Duration::days(5),
            },
        );
        assignments.insert(
            "asg-retail-prod".to_string(),
            ConfigAssignment {
                id: "asg-retail-prod".to_string(),
                name: "Retail Jakarta Production Override".to_string(),
                description: "Enables auto-restart and update checks for Retail Jakarta group."
                    .to_string(),
                target_type: AssignmentTargetType::DeviceGroup,
                target_ids: vec!["grp-retail-jkt".to_string()],
                profile_id: Some("prof-prod".to_string()),
                config_values: prod_vals,
                priority: 50,
                is_active: true,
                created_by: "admin@fleet.local".to_string(),
                created_at: now - Duration::days(2),
                updated_at: now - Duration::days(2),
            },
        );

        // 8. Seed Application Versions
        let mut app_versions = BTreeMap::new();
        app_versions.insert(
            "appv-1.4.7".to_string(),
            ApplicationVersion {
                id: "appv-1.4.7".to_string(),
                app_name: "Android Player".to_string(),
                version_name: "1.4.7".to_string(),
                version_code: 6,
                download_url: "https://portal.example.com/releases/Player-1.4.7.apk".to_string(),
                apk_checksum:
                    "sha256:e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
                        .to_string(),
                release_notes:
                    "Improved offline configuration caching and SSL pinning diagnostics."
                        .to_string(),
                target_android_version: "Android 11+".to_string(),
                release_channel: "production".to_string(),
                deployment_status: "PUBLISHED".to_string(),
                created_by: "admin@fleet.local".to_string(),
                created_at: now - Duration::days(3),
            },
        );
        app_versions.insert(
            "appv-1.4.6".to_string(),
            ApplicationVersion {
                id: "appv-1.4.6".to_string(),
                app_name: "Android Player".to_string(),
                version_name: "1.4.6".to_string(),
                version_code: 5,
                download_url: "https://portal.example.com/releases/Player-1.4.6.apk".to_string(),
                apk_checksum:
                    "sha256:8f434346648f6b96df89dda901c5176b10a6d83961dd3c1ac88b59b2dc327aa4"
                        .to_string(),
                release_notes: "Stability fixes for startup delay handling.".to_string(),
                target_android_version: "Android 11+".to_string(),
                release_channel: "stable".to_string(),
                deployment_status: "ARCHIVED".to_string(),
                created_by: "admin@fleet.local".to_string(),
                created_at: now - Duration::days(14),
            },
        );

        // 9. Seed Audit Logs
        let audit_logs = vec![
            AuditLog {
                id: Uuid::new_v4().to_string(),
                actor_id: "usr-admin".to_string(),
                actor_email: "admin@fleet.local".to_string(),
                actor_role: "ADMIN".to_string(),
                action: "PROFILE_PUBLISHED".to_string(),
                resource_type: "config_profile".to_string(),
                resource_id: "prof-prod".to_string(),
                details: json!({ "version": 2, "note": "Published Production Configuration" }),
                request_id: Some("seed-req-001".to_string()),
                simulated: true,
                created_at: now - Duration::days(2),
            },
            AuditLog {
                id: Uuid::new_v4().to_string(),
                actor_id: "usr-admin".to_string(),
                actor_email: "admin@fleet.local".to_string(),
                actor_role: "ADMIN".to_string(),
                action: "ASSIGNMENT_CREATED".to_string(),
                resource_type: "config_assignment".to_string(),
                resource_id: "asg-retail-prod".to_string(),
                details: json!({ "target_type": "DEVICE_GROUP", "priority": 50 }),
                request_id: Some("seed-req-002".to_string()),
                simulated: true,
                created_at: now - Duration::days(2),
            },
        ];

        // 10. Seed System Settings
        let mut settings = BTreeMap::new();
        settings.insert(
            "deployment.ack_timeout_seconds".to_string(),
            SystemSetting {
                key: "deployment.ack_timeout_seconds".to_string(),
                value: json!(300),
                description:
                    "Seconds before an unacknowledged deployment target is marked TIMED_OUT."
                        .to_string(),
                updated_by: "system@fleet.local".to_string(),
                updated_at: now - Duration::days(5),
            },
        );
        settings.insert(
            "fleet.heartbeat_interval_seconds".to_string(),
            SystemSetting {
                key: "fleet.heartbeat_interval_seconds".to_string(),
                value: json!(60),
                description: "Expected device heartbeat interval in seconds.".to_string(),
                updated_by: "system@fleet.local".to_string(),
                updated_at: now - Duration::days(5),
            },
        );

        Self {
            data: Arc::new(RwLock::new(InMemoryData {
                users,
                sessions: HashMap::new(),
                definitions,
                profiles,
                revisions,
                revision_counter: 2,
                devices,
                groups,
                desired_configs,
                reported_configs,
                device_activities,
                assignments,
                deployments: BTreeMap::new(),
                deployment_targets: BTreeMap::new(),
                deployment_events: HashMap::new(),
                outbox_events: BTreeMap::new(),
                audit_logs,
                app_versions,
                commands: BTreeMap::new(),
                settings,
                simulator_settings: SimulatorSettings {
                    response_delay_ms: default_delay_ms,
                    failure_rate: default_failure_rate,
                    auto_ack_enabled: true,
                },
            })),
        }
    }

    pub fn into_repositories(self) -> Repositories {
        let arc = Arc::new(self);
        Repositories {
            users: arc.clone(),
            configs: arc.clone(),
            profiles: arc.clone(),
            devices: arc.clone(),
            assignments: arc.clone(),
            deployments: arc.clone(),
            audits: arc.clone(),
            ops: arc,
        }
    }
}

fn paginate_vec<T: Clone + serde::Serialize>(
    items: Vec<T>,
    query: &PaginationQuery,
) -> PaginatedResponse<T> {
    let total = items.len() as u64;
    let page = query.page();
    let page_size = query.page_size();
    let offset = ((page - 1) * page_size) as usize;
    let paged = items
        .into_iter()
        .skip(offset)
        .take(page_size as usize)
        .collect();
    PaginatedResponse::new(paged, total, page, page_size)
}

#[async_trait]
impl UserRepository for InMemoryStore {
    async fn find_user_by_email(&self, email: &str) -> Result<Option<User>, AppError> {
        let guard = self.data.read().await;
        Ok(guard
            .users
            .values()
            .find(|u| u.email.eq_ignore_ascii_case(email))
            .cloned())
    }

    async fn find_user_by_id(&self, id: &str) -> Result<Option<User>, AppError> {
        let guard = self.data.read().await;
        Ok(guard.users.get(id).cloned())
    }

    async fn list_users(
        &self,
        query: &PaginationQuery,
    ) -> Result<PaginatedResponse<User>, AppError> {
        let guard = self.data.read().await;
        let search = query.search.as_deref().unwrap_or("").to_lowercase();
        let items: Vec<User> = guard
            .users
            .values()
            .filter(|u| {
                search.is_empty()
                    || u.email.to_lowercase().contains(&search)
                    || u.display_name.to_lowercase().contains(&search)
            })
            .cloned()
            .collect();
        Ok(paginate_vec(items, query))
    }

    async fn create_user(&self, user: User) -> Result<User, AppError> {
        let mut guard = self.data.write().await;
        if guard
            .users
            .values()
            .any(|u| u.email.eq_ignore_ascii_case(&user.email))
        {
            return Err(AppError::Conflict(format!(
                "User email '{}' already exists",
                user.email
            )));
        }
        guard.users.insert(user.id.clone(), user.clone());
        Ok(user)
    }

    async fn update_user(&self, user: User) -> Result<User, AppError> {
        let mut guard = self.data.write().await;
        if !guard.users.contains_key(&user.id) {
            return Err(AppError::NotFound(format!("User '{}' not found", user.id)));
        }
        guard.users.insert(user.id.clone(), user.clone());
        Ok(user)
    }

    async fn create_session(&self, session: AuthSession) -> Result<(), AppError> {
        let mut guard = self.data.write().await;
        guard.sessions.insert(session.token.clone(), session);
        Ok(())
    }

    async fn get_session(&self, token: &str) -> Result<Option<AuthSession>, AppError> {
        let guard = self.data.read().await;
        Ok(guard.sessions.get(token).cloned())
    }

    async fn delete_session(&self, token: &str) -> Result<(), AppError> {
        let mut guard = self.data.write().await;
        guard.sessions.remove(token);
        Ok(())
    }
}

#[async_trait]
impl ConfigurationRepository for InMemoryStore {
    async fn list_definitions(
        &self,
        query: &PaginationQuery,
        category: Option<String>,
        active_only: Option<bool>,
    ) -> Result<PaginatedResponse<ConfigDefinition>, AppError> {
        let guard = self.data.read().await;
        let search = query.search.as_deref().unwrap_or("").to_lowercase();
        let items: Vec<ConfigDefinition> = guard
            .definitions
            .values()
            .filter(|d| {
                category
                    .as_ref()
                    .map(|c| d.category.eq_ignore_ascii_case(c))
                    .unwrap_or(true)
            })
            .filter(|d| active_only.map(|a| !a || d.is_active).unwrap_or(true))
            .filter(|d| {
                search.is_empty()
                    || d.key.to_lowercase().contains(&search)
                    || d.display_name.to_lowercase().contains(&search)
                    || d.category.to_lowercase().contains(&search)
            })
            .cloned()
            .collect();
        Ok(paginate_vec(items, query))
    }

    async fn get_definition_by_id(&self, id: &str) -> Result<Option<ConfigDefinition>, AppError> {
        let guard = self.data.read().await;
        Ok(guard.definitions.get(id).cloned())
    }

    async fn get_definition_by_key(&self, key: &str) -> Result<Option<ConfigDefinition>, AppError> {
        let guard = self.data.read().await;
        Ok(guard.definitions.values().find(|d| d.key == key).cloned())
    }

    async fn create_definition(&self, def: ConfigDefinition) -> Result<ConfigDefinition, AppError> {
        let mut guard = self.data.write().await;
        if guard.definitions.values().any(|d| d.key == def.key) {
            return Err(AppError::Conflict(format!(
                "Configuration key '{}' already exists",
                def.key
            )));
        }
        guard.definitions.insert(def.id.clone(), def.clone());
        Ok(def)
    }

    async fn update_definition(&self, def: ConfigDefinition) -> Result<ConfigDefinition, AppError> {
        let mut guard = self.data.write().await;
        if !guard.definitions.contains_key(&def.id) {
            return Err(AppError::NotFound(format!(
                "Configuration definition '{}' not found",
                def.id
            )));
        }
        guard.definitions.insert(def.id.clone(), def.clone());
        Ok(def)
    }

    async fn delete_definition(&self, id: &str) -> Result<(), AppError> {
        let mut guard = self.data.write().await;
        guard.definitions.remove(id).ok_or_else(|| {
            AppError::NotFound(format!("Configuration definition '{}' not found", id))
        })?;
        Ok(())
    }

    async fn all_active_definitions(&self) -> Result<Vec<ConfigDefinition>, AppError> {
        let guard = self.data.read().await;
        Ok(guard
            .definitions
            .values()
            .filter(|d| d.is_active)
            .cloned()
            .collect())
    }
}

#[async_trait]
impl ProfileRepository for InMemoryStore {
    async fn list_profiles(
        &self,
        query: &PaginationQuery,
    ) -> Result<PaginatedResponse<ConfigProfile>, AppError> {
        let guard = self.data.read().await;
        let search = query.search.as_deref().unwrap_or("").to_lowercase();
        let items: Vec<ConfigProfile> = guard
            .profiles
            .values()
            .filter(|p| {
                search.is_empty()
                    || p.name.to_lowercase().contains(&search)
                    || p.description.to_lowercase().contains(&search)
            })
            .cloned()
            .collect();
        Ok(paginate_vec(items, query))
    }

    async fn get_profile(&self, id: &str) -> Result<Option<ConfigProfile>, AppError> {
        let guard = self.data.read().await;
        Ok(guard.profiles.get(id).cloned())
    }

    async fn create_profile(&self, profile: ConfigProfile) -> Result<ConfigProfile, AppError> {
        let mut guard = self.data.write().await;
        guard.profiles.insert(profile.id.clone(), profile.clone());
        Ok(profile)
    }

    async fn update_profile(&self, profile: ConfigProfile) -> Result<ConfigProfile, AppError> {
        let mut guard = self.data.write().await;
        if !guard.profiles.contains_key(&profile.id) {
            return Err(AppError::NotFound(format!(
                "Profile '{}' not found",
                profile.id
            )));
        }
        guard.profiles.insert(profile.id.clone(), profile.clone());
        Ok(profile)
    }

    async fn list_revisions(
        &self,
        query: &PaginationQuery,
        profile_id: Option<String>,
    ) -> Result<PaginatedResponse<ConfigRevision>, AppError> {
        let guard = self.data.read().await;
        let mut items: Vec<ConfigRevision> = guard
            .revisions
            .values()
            .filter(|r| {
                profile_id
                    .as_ref()
                    .map(|pid| r.profile_id.as_deref() == Some(pid.as_str()))
                    .unwrap_or(true)
            })
            .cloned()
            .collect();
        items.sort_by(|a, b| b.version_number.cmp(&a.version_number));
        Ok(paginate_vec(items, query))
    }

    async fn get_revision(&self, id: &str) -> Result<Option<ConfigRevision>, AppError> {
        let guard = self.data.read().await;
        Ok(guard.revisions.get(id).cloned())
    }

    async fn next_revision_number(&self) -> Result<i64, AppError> {
        let mut guard = self.data.write().await;
        guard.revision_counter += 1;
        Ok(guard.revision_counter)
    }

    async fn create_revision(&self, revision: ConfigRevision) -> Result<ConfigRevision, AppError> {
        let mut guard = self.data.write().await;
        guard
            .revisions
            .insert(revision.id.clone(), revision.clone());
        Ok(revision)
    }
}

#[async_trait]
impl DeviceRepository for InMemoryStore {
    async fn active_device_token_hash(&self, _device_id: &str) -> Result<Option<String>, AppError> {
        Ok(None)
    }

    async fn list_devices(
        &self,
        query: &PaginationQuery,
        status: Option<ConnectionStatus>,
        sync_status: Option<SyncStatus>,
        group_id: Option<String>,
        simulated_only: Option<bool>,
    ) -> Result<PaginatedResponse<Device>, AppError> {
        let guard = self.data.read().await;
        let search = query.search.as_deref().unwrap_or("").to_lowercase();
        let items: Vec<Device> = guard
            .devices
            .values()
            .filter(|d| {
                status
                    .as_ref()
                    .map(|s| &d.connection_status == s)
                    .unwrap_or(true)
            })
            .filter(|d| {
                sync_status
                    .as_ref()
                    .map(|s| &d.sync_status == s)
                    .unwrap_or(true)
            })
            .filter(|d| {
                group_id
                    .as_ref()
                    .map(|g| d.group_ids.iter().any(|gid| gid == g))
                    .unwrap_or(true)
            })
            .filter(|d| {
                simulated_only
                    .map(|sim| d.is_simulated == sim)
                    .unwrap_or(true)
            })
            .filter(|d| {
                search.is_empty()
                    || d.device_id.to_lowercase().contains(&search)
                    || d.name.to_lowercase().contains(&search)
                    || d.model.to_lowercase().contains(&search)
                    || d.location.to_lowercase().contains(&search)
            })
            .cloned()
            .collect();
        Ok(paginate_vec(items, query))
    }

    async fn all_devices(&self) -> Result<Vec<Device>, AppError> {
        let guard = self.data.read().await;
        Ok(guard.devices.values().cloned().collect())
    }

    async fn get_device(&self, id_or_device_id: &str) -> Result<Option<Device>, AppError> {
        let guard = self.data.read().await;
        Ok(guard.devices.get(id_or_device_id).cloned().or_else(|| {
            guard
                .devices
                .values()
                .find(|d| d.id == id_or_device_id)
                .cloned()
        }))
    }

    async fn create_device(&self, device: Device) -> Result<Device, AppError> {
        let mut guard = self.data.write().await;
        if guard.devices.contains_key(&device.device_id) {
            return Err(AppError::Conflict(format!(
                "Device '{}' already exists",
                device.device_id
            )));
        }
        guard
            .devices
            .insert(device.device_id.clone(), device.clone());
        Ok(device)
    }

    async fn create_devices_batch(&self, devices: Vec<Device>) -> Result<Vec<Device>, AppError> {
        let mut guard = self.data.write().await;
        let mut created = Vec::with_capacity(devices.len());
        for d in devices {
            guard.devices.insert(d.device_id.clone(), d.clone());
            created.push(d);
        }
        Ok(created)
    }

    async fn update_device(&self, device: Device) -> Result<Device, AppError> {
        let mut guard = self.data.write().await;
        if !guard.devices.contains_key(&device.device_id) {
            return Err(AppError::NotFound(format!(
                "Device '{}' not found",
                device.device_id
            )));
        }
        guard
            .devices
            .insert(device.device_id.clone(), device.clone());
        Ok(device)
    }

    async fn delete_device(&self, id_or_device_id: &str) -> Result<(), AppError> {
        let mut guard = self.data.write().await;
        let key = if guard.devices.contains_key(id_or_device_id) {
            id_or_device_id.to_string()
        } else {
            guard
                .devices
                .values()
                .find(|d| d.id == id_or_device_id)
                .map(|d| d.device_id.clone())
                .ok_or_else(|| {
                    AppError::NotFound(format!("Device '{}' not found", id_or_device_id))
                })?
        };
        guard.devices.remove(&key);
        Ok(())
    }

    async fn get_desired_config(
        &self,
        device_id: &str,
    ) -> Result<Option<DeviceConfigDesired>, AppError> {
        let guard = self.data.read().await;
        Ok(guard.desired_configs.get(device_id).cloned())
    }

    async fn upsert_desired_config(&self, desired: DeviceConfigDesired) -> Result<(), AppError> {
        let mut guard = self.data.write().await;
        guard
            .desired_configs
            .insert(desired.device_id.clone(), desired);
        Ok(())
    }

    async fn get_reported_config(
        &self,
        device_id: &str,
    ) -> Result<Option<DeviceConfigReported>, AppError> {
        let guard = self.data.read().await;
        Ok(guard.reported_configs.get(device_id).cloned())
    }

    async fn upsert_reported_config(&self, reported: DeviceConfigReported) -> Result<(), AppError> {
        let mut guard = self.data.write().await;
        guard
            .reported_configs
            .insert(reported.device_id.clone(), reported);
        Ok(())
    }

    async fn add_device_activity(&self, entry: DeviceActivityEntry) -> Result<(), AppError> {
        let mut guard = self.data.write().await;
        let list = guard
            .device_activities
            .entry(entry.device_id.clone())
            .or_default();
        list.insert(0, entry);
        if list.len() > 200 {
            list.truncate(200);
        }
        Ok(())
    }

    async fn list_device_activities(
        &self,
        device_id: &str,
        limit: usize,
    ) -> Result<Vec<DeviceActivityEntry>, AppError> {
        let guard = self.data.read().await;
        Ok(guard
            .device_activities
            .get(device_id)
            .map(|v| v.iter().take(limit).cloned().collect())
            .unwrap_or_default())
    }

    async fn list_groups(
        &self,
        query: &PaginationQuery,
    ) -> Result<PaginatedResponse<DeviceGroup>, AppError> {
        let guard = self.data.read().await;
        let search = query.search.as_deref().unwrap_or("").to_lowercase();
        let items: Vec<DeviceGroup> = guard
            .groups
            .values()
            .filter(|g| {
                search.is_empty()
                    || g.name.to_lowercase().contains(&search)
                    || g.description.to_lowercase().contains(&search)
            })
            .cloned()
            .collect();
        Ok(paginate_vec(items, query))
    }

    async fn all_groups(&self) -> Result<Vec<DeviceGroup>, AppError> {
        let guard = self.data.read().await;
        Ok(guard.groups.values().cloned().collect())
    }

    async fn get_group(&self, id: &str) -> Result<Option<DeviceGroup>, AppError> {
        let guard = self.data.read().await;
        Ok(guard.groups.get(id).cloned())
    }

    async fn create_group(&self, group: DeviceGroup) -> Result<DeviceGroup, AppError> {
        let mut guard = self.data.write().await;
        guard.groups.insert(group.id.clone(), group.clone());
        Ok(group)
    }

    async fn update_group(&self, group: DeviceGroup) -> Result<DeviceGroup, AppError> {
        let mut guard = self.data.write().await;
        if !guard.groups.contains_key(&group.id) {
            return Err(AppError::NotFound(format!(
                "Group '{}' not found",
                group.id
            )));
        }
        guard.groups.insert(group.id.clone(), group.clone());
        Ok(group)
    }

    async fn delete_group(&self, id: &str) -> Result<(), AppError> {
        let mut guard = self.data.write().await;
        let has_active_assignment = guard.assignments.values().any(|a| {
            a.is_active
                && a.target_type == AssignmentTargetType::DeviceGroup
                && a.target_ids.iter().any(|tid| tid == id)
        });
        if has_active_assignment {
            return Err(AppError::Conflict(
                "Cannot delete device group while active configuration assignments reference it."
                    .to_string(),
            ));
        }
        guard
            .groups
            .remove(id)
            .ok_or_else(|| AppError::NotFound(format!("Group '{}' not found", id)))?;
        for dev in guard.devices.values_mut() {
            dev.group_ids.retain(|gid| gid != id);
        }
        Ok(())
    }
}

#[async_trait]
impl AssignmentRepository for InMemoryStore {
    async fn list_assignments(
        &self,
        query: &PaginationQuery,
    ) -> Result<PaginatedResponse<ConfigAssignment>, AppError> {
        let guard = self.data.read().await;
        let search = query.search.as_deref().unwrap_or("").to_lowercase();
        let items: Vec<ConfigAssignment> = guard
            .assignments
            .values()
            .filter(|a| {
                search.is_empty()
                    || a.name.to_lowercase().contains(&search)
                    || a.description.to_lowercase().contains(&search)
            })
            .cloned()
            .collect();
        Ok(paginate_vec(items, query))
    }

    async fn all_active_assignments(&self) -> Result<Vec<ConfigAssignment>, AppError> {
        let guard = self.data.read().await;
        Ok(guard
            .assignments
            .values()
            .filter(|a| a.is_active)
            .cloned()
            .collect())
    }

    async fn get_assignment(&self, id: &str) -> Result<Option<ConfigAssignment>, AppError> {
        let guard = self.data.read().await;
        Ok(guard.assignments.get(id).cloned())
    }

    async fn create_assignment(
        &self,
        assignment: ConfigAssignment,
    ) -> Result<ConfigAssignment, AppError> {
        let mut guard = self.data.write().await;
        guard
            .assignments
            .insert(assignment.id.clone(), assignment.clone());
        Ok(assignment)
    }

    async fn update_assignment(
        &self,
        assignment: ConfigAssignment,
    ) -> Result<ConfigAssignment, AppError> {
        let mut guard = self.data.write().await;
        if !guard.assignments.contains_key(&assignment.id) {
            return Err(AppError::NotFound(format!(
                "Assignment '{}' not found",
                assignment.id
            )));
        }
        guard
            .assignments
            .insert(assignment.id.clone(), assignment.clone());
        Ok(assignment)
    }

    async fn delete_assignment(&self, id: &str) -> Result<(), AppError> {
        let mut guard = self.data.write().await;
        guard
            .assignments
            .remove(id)
            .ok_or_else(|| AppError::NotFound(format!("Assignment '{}' not found", id)))?;
        Ok(())
    }
}

#[async_trait]
impl DeploymentRepository for InMemoryStore {
    async fn list_deployments(
        &self,
        query: &PaginationQuery,
    ) -> Result<PaginatedResponse<Deployment>, AppError> {
        let guard = self.data.read().await;
        let mut items: Vec<Deployment> = guard.deployments.values().cloned().collect();
        items.sort_by(|a, b| b.created_at.cmp(&a.created_at));
        Ok(paginate_vec(items, query))
    }

    async fn get_deployment(&self, id: &str) -> Result<Option<Deployment>, AppError> {
        let guard = self.data.read().await;
        Ok(guard.deployments.get(id).cloned())
    }

    async fn find_by_idempotency_key(&self, key: &str) -> Result<Option<Deployment>, AppError> {
        let guard = self.data.read().await;
        Ok(guard
            .deployments
            .values()
            .find(|d| d.idempotency_key == key)
            .cloned())
    }

    async fn create_deployment(
        &self,
        deployment: Deployment,
        targets: Vec<DeploymentTarget>,
        outbox: Vec<OutboxEvent>,
    ) -> Result<Deployment, AppError> {
        let mut guard = self.data.write().await;
        guard
            .deployments
            .insert(deployment.id.clone(), deployment.clone());
        for t in targets {
            guard.deployment_targets.insert(t.id.clone(), t);
        }
        for o in outbox {
            guard.outbox_events.insert(o.id.clone(), o);
        }
        Ok(deployment)
    }

    async fn update_deployment(&self, deployment: Deployment) -> Result<(), AppError> {
        let mut guard = self.data.write().await;
        guard.deployments.insert(deployment.id.clone(), deployment);
        Ok(())
    }

    async fn list_deployment_targets(
        &self,
        deployment_id: &str,
        query: &PaginationQuery,
    ) -> Result<PaginatedResponse<DeploymentTarget>, AppError> {
        let guard = self.data.read().await;
        let items: Vec<DeploymentTarget> = guard
            .deployment_targets
            .values()
            .filter(|t| t.deployment_id == deployment_id)
            .cloned()
            .collect();
        Ok(paginate_vec(items, query))
    }

    async fn list_targets_for_device(
        &self,
        device_id: &str,
    ) -> Result<Vec<DeploymentTarget>, AppError> {
        let guard = self.data.read().await;
        let mut items: Vec<DeploymentTarget> = guard
            .deployment_targets
            .values()
            .filter(|t| t.device_id == device_id)
            .cloned()
            .collect();
        items.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
        Ok(items)
    }

    async fn get_target_by_correlation(
        &self,
        correlation_id: &str,
    ) -> Result<Option<DeploymentTarget>, AppError> {
        let guard = self.data.read().await;
        Ok(guard
            .deployment_targets
            .values()
            .find(|t| t.correlation_id == correlation_id)
            .cloned())
    }

    async fn update_deployment_target(&self, target: DeploymentTarget) -> Result<(), AppError> {
        let mut guard = self.data.write().await;
        guard.deployment_targets.insert(target.id.clone(), target);
        Ok(())
    }

    async fn add_deployment_event(&self, event: DeploymentEvent) -> Result<(), AppError> {
        let mut guard = self.data.write().await;
        guard
            .deployment_events
            .entry(event.deployment_id.clone())
            .or_default()
            .push(event);
        Ok(())
    }

    async fn list_deployment_events(
        &self,
        deployment_id: &str,
    ) -> Result<Vec<DeploymentEvent>, AppError> {
        let guard = self.data.read().await;
        Ok(guard
            .deployment_events
            .get(deployment_id)
            .cloned()
            .unwrap_or_default())
    }

    async fn list_pending_outbox(&self, limit: usize) -> Result<Vec<OutboxEvent>, AppError> {
        let guard = self.data.read().await;
        let now = Utc::now();
        Ok(guard
            .outbox_events
            .values()
            .filter(|o| {
                o.status == crate::domain::deployment::OutboxStatus::Pending
                    && o.next_retry_at <= now
            })
            .take(limit)
            .cloned()
            .collect())
    }

    async fn update_outbox_event(&self, event: OutboxEvent) -> Result<(), AppError> {
        let mut guard = self.data.write().await;
        guard.outbox_events.insert(event.id.clone(), event);
        Ok(())
    }

    async fn recalculate_deployment_counts(
        &self,
        deployment_id: &str,
    ) -> Result<Option<Deployment>, AppError> {
        let mut guard = self.data.write().await;
        let targets: Vec<DeploymentTarget> = guard
            .deployment_targets
            .values()
            .filter(|t| t.deployment_id == deployment_id)
            .cloned()
            .collect();
        if let Some(mut dep) = guard.deployments.get(deployment_id).cloned() {
            let applied = targets
                .iter()
                .filter(|t| t.status == PerDeviceStatus::Applied)
                .count() as u64;
            let failed = targets
                .iter()
                .filter(|t| {
                    matches!(
                        t.status,
                        PerDeviceStatus::Failed | PerDeviceStatus::TimedOut
                    )
                })
                .count() as u64;
            let pending = targets
                .iter()
                .filter(|t| {
                    matches!(
                        t.status,
                        PerDeviceStatus::Pending
                            | PerDeviceStatus::Dispatched
                            | PerDeviceStatus::Received
                            | PerDeviceStatus::Applying
                            | PerDeviceStatus::Deferred
                    )
                })
                .count() as u64;

            dep.applied_count = applied;
            dep.failed_count = failed;
            dep.pending_count = pending;
            dep.status = if pending == 0 && failed == 0 && applied > 0 {
                crate::domain::deployment::AggregateDeploymentStatus::Completed
            } else if pending == 0 && applied > 0 && failed > 0 {
                crate::domain::deployment::AggregateDeploymentStatus::PartiallyCompleted
            } else if pending == 0 && failed > 0 && applied == 0 {
                crate::domain::deployment::AggregateDeploymentStatus::Failed
            } else {
                crate::domain::deployment::AggregateDeploymentStatus::InProgress
            };
            dep.updated_at = Utc::now();
            guard
                .deployments
                .insert(deployment_id.to_string(), dep.clone());
            Ok(Some(dep))
        } else {
            Ok(None)
        }
    }

    async fn mark_previous_targets_superseded(
        &self,
        device_id: &str,
        current_deployment_id: &str,
    ) -> Result<(), AppError> {
        let mut guard = self.data.write().await;
        let now = Utc::now();
        for t in guard.deployment_targets.values_mut() {
            if t.device_id == device_id
                && t.deployment_id != current_deployment_id
                && matches!(
                    t.status,
                    PerDeviceStatus::Pending
                        | PerDeviceStatus::Dispatched
                        | PerDeviceStatus::Received
                        | PerDeviceStatus::Deferred
                )
            {
                t.status = PerDeviceStatus::Superseded;
                t.updated_at = now;
            }
        }
        Ok(())
    }

    async fn count_targets_by_status(&self, status: PerDeviceStatus) -> Result<u64, AppError> {
        let guard = self.data.read().await;
        Ok(guard
            .deployment_targets
            .values()
            .filter(|t| t.status == status)
            .count() as u64)
    }
}

#[async_trait]
impl AuditRepository for InMemoryStore {
    async fn record_audit(&self, log: AuditLog) -> Result<(), AppError> {
        let mut guard = self.data.write().await;
        guard.audit_logs.insert(0, log);
        if guard.audit_logs.len() > 2000 {
            guard.audit_logs.truncate(2000);
        }
        Ok(())
    }

    async fn list_audit_logs(
        &self,
        query: &PaginationQuery,
        resource_type: Option<String>,
        actor_email: Option<String>,
    ) -> Result<PaginatedResponse<AuditLog>, AppError> {
        let guard = self.data.read().await;
        let search = query.search.as_deref().unwrap_or("").to_lowercase();
        let items: Vec<AuditLog> = guard
            .audit_logs
            .iter()
            .filter(|a| {
                resource_type
                    .as_ref()
                    .map(|rt| a.resource_type.eq_ignore_ascii_case(rt))
                    .unwrap_or(true)
            })
            .filter(|a| {
                actor_email
                    .as_ref()
                    .map(|em| a.actor_email.to_lowercase().contains(&em.to_lowercase()))
                    .unwrap_or(true)
            })
            .filter(|a| {
                search.is_empty()
                    || a.action.to_lowercase().contains(&search)
                    || a.resource_id.to_lowercase().contains(&search)
                    || a.actor_email.to_lowercase().contains(&search)
            })
            .cloned()
            .collect();
        Ok(paginate_vec(items, query))
    }
}

#[async_trait]
impl OperationsRepository for InMemoryStore {
    async fn list_app_versions(
        &self,
        query: &PaginationQuery,
    ) -> Result<PaginatedResponse<ApplicationVersion>, AppError> {
        let guard = self.data.read().await;
        let mut items: Vec<ApplicationVersion> = guard.app_versions.values().cloned().collect();
        items.sort_by(|a, b| b.version_code.cmp(&a.version_code));
        Ok(paginate_vec(items, query))
    }

    async fn create_app_version(
        &self,
        version: ApplicationVersion,
    ) -> Result<ApplicationVersion, AppError> {
        let mut guard = self.data.write().await;
        guard
            .app_versions
            .insert(version.id.clone(), version.clone());
        Ok(version)
    }

    async fn list_commands(
        &self,
        query: &PaginationQuery,
        device_id: Option<String>,
    ) -> Result<PaginatedResponse<RemoteCommand>, AppError> {
        let guard = self.data.read().await;
        let mut items: Vec<RemoteCommand> = guard
            .commands
            .values()
            .filter(|c| {
                device_id
                    .as_ref()
                    .map(|d| c.target_device_id == *d)
                    .unwrap_or(true)
            })
            .cloned()
            .collect();
        items.sort_by(|a, b| b.created_at.cmp(&a.created_at));
        Ok(paginate_vec(items, query))
    }

    async fn create_command(&self, cmd: RemoteCommand) -> Result<RemoteCommand, AppError> {
        let mut guard = self.data.write().await;
        guard.commands.insert(cmd.id.clone(), cmd.clone());
        Ok(cmd)
    }

    async fn update_command_status(
        &self,
        id: &str,
        status: CommandStatus,
        result_message: Option<String>,
    ) -> Result<Option<RemoteCommand>, AppError> {
        let mut guard = self.data.write().await;
        if let Some(cmd) = guard.commands.get_mut(id) {
            cmd.status = status;
            cmd.result_message = result_message;
            cmd.updated_at = Utc::now();
            return Ok(Some(cmd.clone()));
        }
        Ok(None)
    }

    async fn list_settings(&self) -> Result<Vec<SystemSetting>, AppError> {
        let guard = self.data.read().await;
        Ok(guard.settings.values().cloned().collect())
    }

    async fn upsert_setting(&self, setting: SystemSetting) -> Result<SystemSetting, AppError> {
        let mut guard = self.data.write().await;
        guard.settings.insert(setting.key.clone(), setting.clone());
        Ok(setting)
    }

    async fn get_simulator_settings(&self) -> Result<SimulatorSettings, AppError> {
        let guard = self.data.read().await;
        Ok(guard.simulator_settings.clone())
    }

    async fn update_simulator_settings(
        &self,
        settings: SimulatorSettings,
    ) -> Result<SimulatorSettings, AppError> {
        let mut guard = self.data.write().await;
        guard.simulator_settings = settings.clone();
        Ok(settings)
    }

    async fn get_overview_metrics(&self) -> Result<OverviewMetrics, AppError> {
        let guard = self.data.read().await;
        let total_devices = guard.devices.len() as u64;
        let online_devices = guard
            .devices
            .values()
            .filter(|d| d.connection_status == ConnectionStatus::Online)
            .count() as u64;
        let offline_devices = guard
            .devices
            .values()
            .filter(|d| d.connection_status == ConnectionStatus::Offline)
            .count() as u64;
        let unknown_devices = guard
            .devices
            .values()
            .filter(|d| d.connection_status == ConnectionStatus::Unknown)
            .count() as u64;
        let total_device_groups = guard.groups.len() as u64;
        let active_profiles = guard
            .profiles
            .values()
            .filter(|p| p.status == ProfileStatus::Published)
            .count() as u64;
        let pending_deployments = guard
            .devices
            .values()
            .filter(|d| matches!(d.sync_status, SyncStatus::Pending | SyncStatus::Applying))
            .count() as u64;
        let applied_configurations = guard
            .devices
            .values()
            .filter(|d| d.sync_status == SyncStatus::InSync)
            .count() as u64;
        let failed_configurations = guard
            .devices
            .values()
            .filter(|d| d.sync_status == SyncStatus::Failed)
            .count() as u64;
        let configuration_drift = guard
            .devices
            .values()
            .filter(|d| d.desired_version != d.reported_version)
            .count() as u64;

        // App version distribution
        let mut ver_counts: BTreeMap<String, u64> = BTreeMap::new();
        for d in guard.devices.values() {
            *ver_counts.entry(d.app_version.clone()).or_insert(0) += 1;
        }
        let app_version_distribution = ver_counts
            .into_iter()
            .map(|(name, count)| DistributionPoint { name, count })
            .collect();

        // Group distribution
        let group_distribution = guard
            .groups
            .values()
            .map(|g| DistributionPoint {
                name: g.name.clone(),
                count: g.member_device_ids.len() as u64,
            })
            .collect();

        let connectivity_trend = vec![
            TrendPoint {
                label: "00:00".to_string(),
                online: online_devices.saturating_sub(1),
                offline: offline_devices + 1,
            },
            TrendPoint {
                label: "04:00".to_string(),
                online: online_devices.saturating_sub(1),
                offline: offline_devices + 1,
            },
            TrendPoint {
                label: "08:00".to_string(),
                online: online_devices,
                offline: offline_devices,
            },
            TrendPoint {
                label: "12:00".to_string(),
                online: online_devices,
                offline: offline_devices,
            },
            TrendPoint {
                label: "Now".to_string(),
                online: online_devices,
                offline: offline_devices,
            },
        ];

        let deployment_trend = vec![
            DeploymentTrendPoint {
                label: "D-3".to_string(),
                applied: 2,
                failed: 0,
                pending: 0,
            },
            DeploymentTrendPoint {
                label: "D-2".to_string(),
                applied: 4,
                failed: 1,
                pending: 0,
            },
            DeploymentTrendPoint {
                label: "D-1".to_string(),
                applied: applied_configurations,
                failed: failed_configurations,
                pending: pending_deployments,
            },
            DeploymentTrendPoint {
                label: "Today".to_string(),
                applied: applied_configurations,
                failed: failed_configurations,
                pending: pending_deployments,
            },
        ];

        Ok(OverviewMetrics {
            total_devices,
            online_devices,
            offline_devices,
            unknown_devices,
            total_device_groups,
            active_profiles,
            pending_deployments,
            applied_configurations,
            failed_configurations,
            configuration_drift,
            connectivity_trend,
            deployment_trend,
            app_version_distribution,
            group_distribution,
        })
    }
}
