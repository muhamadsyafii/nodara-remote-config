-- Initial MySQL 8.x Schema for Remote Configuration & Android Fleet Management
-- Designed with portable SQL conventions to ease future PostgreSQL migration.

CREATE TABLE IF NOT EXISTS users (
    id VARCHAR(64) PRIMARY KEY,
    email VARCHAR(255) NOT NULL UNIQUE,
    display_name VARCHAR(255) NOT NULL,
    password_hash VARCHAR(255) NOT NULL,
    role VARCHAR(32) NOT NULL,
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    created_at DATETIME(6) NOT NULL,
    updated_at DATETIME(6) NOT NULL,
    INDEX idx_users_role (role)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE IF NOT EXISTS roles (
    id VARCHAR(64) PRIMARY KEY,
    name VARCHAR(32) NOT NULL UNIQUE,
    description TEXT NOT NULL,
    created_at DATETIME(6) NOT NULL
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE IF NOT EXISTS permissions (
    id VARCHAR(64) PRIMARY KEY,
    code VARCHAR(64) NOT NULL UNIQUE,
    description TEXT NOT NULL
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE IF NOT EXISTS user_roles (
    user_id VARCHAR(64) NOT NULL,
    role_id VARCHAR(64) NOT NULL,
    assigned_at DATETIME(6) NOT NULL,
    PRIMARY KEY (user_id, role_id),
    CONSTRAINT fk_user_roles_user FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE CASCADE,
    CONSTRAINT fk_user_roles_role FOREIGN KEY (role_id) REFERENCES roles(id) ON DELETE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE IF NOT EXISTS role_permissions (
    role_id VARCHAR(64) NOT NULL,
    permission_id VARCHAR(64) NOT NULL,
    PRIMARY KEY (role_id, permission_id),
    CONSTRAINT fk_role_perm_role FOREIGN KEY (role_id) REFERENCES roles(id) ON DELETE CASCADE,
    CONSTRAINT fk_role_perm_perm FOREIGN KEY (permission_id) REFERENCES permissions(id) ON DELETE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE IF NOT EXISTS devices (
    id VARCHAR(64) PRIMARY KEY,
    device_id VARCHAR(128) NOT NULL UNIQUE,
    name VARCHAR(255) NOT NULL,
    model VARCHAR(128) NOT NULL,
    manufacturer VARCHAR(128) NOT NULL,
    android_version VARCHAR(32) NOT NULL,
    app_version VARCHAR(64) NOT NULL,
    app_version_code BIGINT NOT NULL,
    location VARCHAR(255) NOT NULL,
    ip_address VARCHAR(64) NULL,
    connection_status VARCHAR(32) NOT NULL DEFAULT 'UNKNOWN',
    sync_status VARCHAR(32) NOT NULL DEFAULT 'UNKNOWN',
    desired_version BIGINT NOT NULL DEFAULT 0,
    reported_version BIGINT NOT NULL DEFAULT 0,
    last_seen_at DATETIME(6) NULL,
    last_config_sync_at DATETIME(6) NULL,
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    is_simulated BOOLEAN NOT NULL DEFAULT FALSE,
    registered_at DATETIME(6) NOT NULL,
    updated_at DATETIME(6) NOT NULL,
    INDEX idx_devices_conn_status (connection_status),
    INDEX idx_devices_sync_status (sync_status),
    INDEX idx_devices_app_version (app_version_code)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE IF NOT EXISTS device_groups (
    id VARCHAR(64) PRIMARY KEY,
    name VARCHAR(255) NOT NULL UNIQUE,
    description TEXT NOT NULL,
    group_type VARCHAR(32) NOT NULL,
    created_by VARCHAR(255) NOT NULL,
    created_at DATETIME(6) NOT NULL,
    updated_at DATETIME(6) NOT NULL
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE IF NOT EXISTS device_group_members (
    group_id VARCHAR(64) NOT NULL,
    device_id VARCHAR(128) NOT NULL,
    added_at DATETIME(6) NOT NULL,
    PRIMARY KEY (group_id, device_id),
    CONSTRAINT fk_dgm_group FOREIGN KEY (group_id) REFERENCES device_groups(id) ON DELETE CASCADE,
    CONSTRAINT fk_dgm_device FOREIGN KEY (device_id) REFERENCES devices(device_id) ON DELETE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE IF NOT EXISTS device_tags (
    device_id VARCHAR(128) NOT NULL,
    tag VARCHAR(64) NOT NULL,
    PRIMARY KEY (device_id, tag),
    CONSTRAINT fk_device_tags_device FOREIGN KEY (device_id) REFERENCES devices(device_id) ON DELETE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE IF NOT EXISTS device_credentials (
    id VARCHAR(64) PRIMARY KEY,
    device_id VARCHAR(128) NOT NULL UNIQUE,
    token_hash VARCHAR(255) NOT NULL,
    mqtt_username VARCHAR(128) NULL,
    is_revoked BOOLEAN NOT NULL DEFAULT FALSE,
    created_at DATETIME(6) NOT NULL,
    expires_at DATETIME(6) NULL,
    CONSTRAINT fk_dev_cred_device FOREIGN KEY (device_id) REFERENCES devices(device_id) ON DELETE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE IF NOT EXISTS config_definitions (
    id VARCHAR(64) PRIMARY KEY,
    param_key VARCHAR(128) NOT NULL UNIQUE,
    display_name VARCHAR(255) NOT NULL,
    description TEXT NOT NULL,
    category VARCHAR(128) NOT NULL,
    data_type VARCHAR(32) NOT NULL,
    default_value JSON NOT NULL,
    validation_rules JSON NOT NULL,
    is_required BOOLEAN NOT NULL DEFAULT FALSE,
    is_sensitive BOOLEAN NOT NULL DEFAULT FALSE,
    requires_restart BOOLEAN NOT NULL DEFAULT FALSE,
    risk_level VARCHAR(32) NOT NULL DEFAULT 'LOW',
    min_app_version_code BIGINT NULL,
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    version BIGINT NOT NULL DEFAULT 1,
    created_by VARCHAR(255) NOT NULL,
    updated_by VARCHAR(255) NOT NULL,
    created_at DATETIME(6) NOT NULL,
    updated_at DATETIME(6) NOT NULL,
    INDEX idx_cfg_def_category (category)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE IF NOT EXISTS config_profiles (
    id VARCHAR(64) PRIMARY KEY,
    name VARCHAR(255) NOT NULL UNIQUE,
    description TEXT NOT NULL,
    status VARCHAR(32) NOT NULL DEFAULT 'DRAFT',
    current_revision BIGINT NOT NULL DEFAULT 1,
    created_by VARCHAR(255) NOT NULL,
    updated_by VARCHAR(255) NOT NULL,
    created_at DATETIME(6) NOT NULL,
    updated_at DATETIME(6) NOT NULL
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE IF NOT EXISTS config_profile_values (
    profile_id VARCHAR(64) NOT NULL,
    param_key VARCHAR(128) NOT NULL,
    param_value JSON NOT NULL,
    updated_at DATETIME(6) NOT NULL,
    PRIMARY KEY (profile_id, param_key),
    CONSTRAINT fk_cpv_profile FOREIGN KEY (profile_id) REFERENCES config_profiles(id) ON DELETE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE IF NOT EXISTS config_revisions (
    id VARCHAR(64) PRIMARY KEY,
    profile_id VARCHAR(64) NULL,
    version_number BIGINT NOT NULL UNIQUE,
    snapshot JSON NOT NULL,
    previous_revision_id VARCHAR(64) NULL,
    changed_parameters JSON NOT NULL,
    created_by VARCHAR(255) NOT NULL,
    change_reason TEXT NOT NULL,
    deployment_target_summary VARCHAR(255) NULL,
    checksum VARCHAR(128) NOT NULL,
    created_at DATETIME(6) NOT NULL,
    INDEX idx_rev_version (version_number)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE IF NOT EXISTS config_assignments (
    id VARCHAR(64) PRIMARY KEY,
    name VARCHAR(255) NOT NULL,
    description TEXT NOT NULL,
    target_type VARCHAR(32) NOT NULL,
    profile_id VARCHAR(64) NULL,
    config_values JSON NOT NULL,
    priority INT NOT NULL DEFAULT 10,
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    created_by VARCHAR(255) NOT NULL,
    created_at DATETIME(6) NOT NULL,
    updated_at DATETIME(6) NOT NULL,
    INDEX idx_asg_priority (priority)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE IF NOT EXISTS assignment_targets (
    assignment_id VARCHAR(64) NOT NULL,
    target_id VARCHAR(128) NOT NULL,
    PRIMARY KEY (assignment_id, target_id),
    CONSTRAINT fk_at_assignment FOREIGN KEY (assignment_id) REFERENCES config_assignments(id) ON DELETE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE IF NOT EXISTS deployments (
    id VARCHAR(64) PRIMARY KEY,
    idempotency_key VARCHAR(128) NOT NULL UNIQUE,
    revision_id VARCHAR(64) NOT NULL,
    version_number BIGINT NOT NULL,
    target_type VARCHAR(32) NOT NULL,
    target_ids JSON NOT NULL,
    target_snapshot_device_ids JSON NOT NULL,
    status VARCHAR(32) NOT NULL,
    change_reason TEXT NOT NULL,
    total_targets BIGINT NOT NULL,
    applied_count BIGINT NOT NULL DEFAULT 0,
    failed_count BIGINT NOT NULL DEFAULT 0,
    pending_count BIGINT NOT NULL DEFAULT 0,
    created_by VARCHAR(255) NOT NULL,
    created_at DATETIME(6) NOT NULL,
    updated_at DATETIME(6) NOT NULL,
    INDEX idx_dep_status (status),
    INDEX idx_dep_created (created_at)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE IF NOT EXISTS deployment_targets (
    id VARCHAR(64) PRIMARY KEY,
    deployment_id VARCHAR(64) NOT NULL,
    device_id VARCHAR(128) NOT NULL,
    status VARCHAR(32) NOT NULL,
    correlation_id VARCHAR(128) NOT NULL UNIQUE,
    attempts INT NOT NULL DEFAULT 0,
    last_error TEXT NULL,
    dispatched_at DATETIME(6) NULL,
    acked_at DATETIME(6) NULL,
    updated_at DATETIME(6) NOT NULL,
    INDEX idx_dt_dep (deployment_id),
    INDEX idx_dt_device (device_id),
    CONSTRAINT fk_dt_deployment FOREIGN KEY (deployment_id) REFERENCES deployments(id) ON DELETE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE IF NOT EXISTS deployment_events (
    id VARCHAR(64) PRIMARY KEY,
    deployment_id VARCHAR(64) NOT NULL,
    device_id VARCHAR(128) NOT NULL,
    status VARCHAR(32) NOT NULL,
    correlation_id VARCHAR(128) NOT NULL,
    message TEXT NOT NULL,
    simulated BOOLEAN NOT NULL DEFAULT FALSE,
    created_at DATETIME(6) NOT NULL,
    INDEX idx_de_dep (deployment_id)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE IF NOT EXISTS device_config_desired (
    device_id VARCHAR(128) PRIMARY KEY,
    revision_id VARCHAR(64) NOT NULL,
    version_number BIGINT NOT NULL,
    config_snapshot JSON NOT NULL,
    checksum VARCHAR(128) NOT NULL,
    updated_at DATETIME(6) NOT NULL
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE IF NOT EXISTS device_config_reported (
    device_id VARCHAR(128) PRIMARY KEY,
    version_number BIGINT NOT NULL,
    config_snapshot JSON NOT NULL,
    checksum VARCHAR(128) NOT NULL,
    status VARCHAR(32) NOT NULL,
    last_error TEXT NULL,
    reported_at DATETIME(6) NOT NULL
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE IF NOT EXISTS application_versions (
    id VARCHAR(64) PRIMARY KEY,
    app_name VARCHAR(255) NOT NULL,
    version_name VARCHAR(64) NOT NULL,
    version_code BIGINT NOT NULL,
    download_url VARCHAR(512) NOT NULL,
    apk_checksum VARCHAR(128) NOT NULL,
    release_notes TEXT NOT NULL,
    target_android_version VARCHAR(64) NOT NULL,
    release_channel VARCHAR(64) NOT NULL,
    deployment_status VARCHAR(32) NOT NULL,
    created_by VARCHAR(255) NOT NULL,
    created_at DATETIME(6) NOT NULL
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE IF NOT EXISTS command_requests (
    id VARCHAR(64) PRIMARY KEY,
    command_type VARCHAR(64) NOT NULL,
    target_device_id VARCHAR(128) NOT NULL,
    payload JSON NOT NULL,
    requested_by VARCHAR(255) NOT NULL,
    status VARCHAR(32) NOT NULL,
    simulated BOOLEAN NOT NULL DEFAULT FALSE,
    expires_at DATETIME(6) NOT NULL,
    created_at DATETIME(6) NOT NULL,
    updated_at DATETIME(6) NOT NULL,
    INDEX idx_cmd_device (target_device_id)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE IF NOT EXISTS command_results (
    id VARCHAR(64) PRIMARY KEY,
    command_id VARCHAR(64) NOT NULL,
    device_id VARCHAR(128) NOT NULL,
    status VARCHAR(32) NOT NULL,
    result_message TEXT NULL,
    created_at DATETIME(6) NOT NULL,
    CONSTRAINT fk_cmd_res_cmd FOREIGN KEY (command_id) REFERENCES command_requests(id) ON DELETE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE IF NOT EXISTS audit_logs (
    id VARCHAR(64) PRIMARY KEY,
    actor_id VARCHAR(64) NOT NULL,
    actor_email VARCHAR(255) NOT NULL,
    actor_role VARCHAR(32) NOT NULL,
    action VARCHAR(128) NOT NULL,
    resource_type VARCHAR(64) NOT NULL,
    resource_id VARCHAR(128) NOT NULL,
    details JSON NOT NULL,
    request_id VARCHAR(128) NULL,
    simulated BOOLEAN NOT NULL DEFAULT FALSE,
    created_at DATETIME(6) NOT NULL,
    INDEX idx_audit_resource (resource_type, resource_id),
    INDEX idx_audit_created (created_at)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE IF NOT EXISTS system_settings (
    setting_key VARCHAR(128) PRIMARY KEY,
    setting_value JSON NOT NULL,
    description TEXT NOT NULL,
    updated_by VARCHAR(255) NOT NULL,
    updated_at DATETIME(6) NOT NULL
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE IF NOT EXISTS outbox_events (
    id VARCHAR(64) PRIMARY KEY,
    event_type VARCHAR(128) NOT NULL,
    aggregate_id VARCHAR(128) NOT NULL,
    payload JSON NOT NULL,
    correlation_id VARCHAR(128) NOT NULL,
    status VARCHAR(32) NOT NULL DEFAULT 'PENDING',
    retry_count INT NOT NULL DEFAULT 0,
    max_retries INT NOT NULL DEFAULT 5,
    next_retry_at DATETIME(6) NOT NULL,
    created_at DATETIME(6) NOT NULL,
    INDEX idx_outbox_status_retry (status, next_retry_at)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

