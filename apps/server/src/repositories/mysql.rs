use argon2::{
    password_hash::{rand_core::OsRng, PasswordHasher, SaltString},
    Argon2,
};
use async_trait::async_trait;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use sqlx::mysql::MySqlPoolOptions;
use sqlx::{MySqlPool, Row};
use std::sync::Arc;
use std::time::Duration;
use uuid::Uuid;

use crate::domain::{
    assignment::{AssignmentTargetType, ConfigAssignment},
    auth::{AuthSession, RoleName, User},
    config::{
        ConfigDataType, ConfigDefinition, ConfigProfile, ConfigRevision, DiffEntry, ProfileStatus,
        RiskLevel,
    },
    deployment::{
        AggregateDeploymentStatus, Deployment, DeploymentEvent, DeploymentTarget, OutboxEvent,
        OutboxStatus, PerDeviceStatus,
    },
    device::{
        ConnectionStatus, Device, DeviceActivityEntry, DeviceConfigDesired, DeviceConfigReported,
        DeviceGroup, GroupType, SyncStatus,
    },
    operations::{
        ApplicationVersion, AuditLog, CommandStatus, CommandType, DeploymentTrendPoint,
        DistributionPoint, OverviewMetrics, RemoteCommand, SimulatorSettings, SystemSetting,
        TrendPoint,
    },
};
use crate::repositories::{
    AssignmentRepository, AuditRepository, ConfigurationRepository, DeploymentRepository,
    DeviceRepository, OperationsRepository, ProfileRepository, Repositories, UserRepository,
};
use crate::shared::{AppError, PaginatedResponse, PaginationQuery};

fn map_sqlx_err(e: sqlx::Error) -> AppError {
    match &e {
        sqlx::Error::Database(db_err) if db_err.is_unique_violation() => {
            AppError::Conflict(format!("Duplicate record: {}", db_err.message()))
        }
        sqlx::Error::RowNotFound => AppError::NotFound("Record not found".to_string()),
        _ => AppError::Internal(format!("Database error: {}", e)),
    }
}

fn enum_to_str<T: Serialize>(val: &T) -> String {
    serde_json::to_value(val)
        .ok()
        .and_then(|v| v.as_str().map(|s| s.to_string()))
        .unwrap_or_default()
}

fn str_to_enum<T: for<'de> Deserialize<'de>>(s: &str, default_val: T) -> T {
    serde_json::from_value(serde_json::Value::String(s.to_string())).unwrap_or(default_val)
}

#[derive(Clone)]
pub struct MySqlDatabase {
    pub pool: MySqlPool,
}

impl MySqlDatabase {
    pub async fn connect(database_url: &str, max_connections: u32) -> Result<Self, AppError> {
        let pool = MySqlPoolOptions::new()
            .max_connections(max_connections)
            .acquire_timeout(Duration::from_secs(10))
            .connect(database_url)
            .await
            .map_err(|e| {
                AppError::ServiceUnavailable(format!(
                    "Failed to connect to the database: {}. Verify DATABASE_URL and ensure MySQL or MariaDB is running.",
                    e
                ))
            })?;

        Ok(Self { pool })
    }

    pub async fn run_migrations(&self) -> Result<(), AppError> {
        sqlx::migrate!("./migrations/mysql")
            .run(&self.pool)
            .await
            .map_err(|e| AppError::Internal(format!("MySQL migration failed: {}", e)))?;
        Ok(())
    }

    pub async fn seed_if_empty(&self) -> Result<(), AppError> {
        let user_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM users")
            .fetch_one(&self.pool)
            .await
            .map_err(map_sqlx_err)?;

        let now = Utc::now();
        let mock_auth_enabled = std::env::var("MOCK_AUTH_ENABLED")
            .map(|v| v.eq_ignore_ascii_case("true"))
            .unwrap_or(false);

        if user_count == 0 || mock_auth_enabled {
            let default_pass = std::env::var("INITIAL_ADMIN_PASSWORD")
                .unwrap_or_else(|_| "ChangeMeAdmin#2026!".to_string());

            let seed_accounts = if mock_auth_enabled {
                vec![
                    (
                        "usr-seed-superadmin",
                        "superadmin@fleet.local",
                        "Super Administrator",
                        "SUPER_ADMIN",
                    ),
                    (
                        "usr-seed-admin",
                        "admin@fleet.local",
                        "Fleet Administrator",
                        "ADMIN",
                    ),
                    (
                        "usr-seed-operator",
                        "operator@fleet.local",
                        "Fleet Operator",
                        "OPERATOR",
                    ),
                    (
                        "usr-seed-viewer",
                        "viewer@fleet.local",
                        "Audit Viewer",
                        "VIEWER",
                    ),
                ]
            } else {
                vec![(
                    "usr-seed-superadmin",
                    "admin@fleet.local",
                    "Fleet Administrator",
                    "SUPER_ADMIN",
                )]
            };

            for (id, email, name, role) in seed_accounts {
                let exists: i64 =
                    sqlx::query_scalar("SELECT COUNT(*) FROM users WHERE LOWER(email) = LOWER(?)")
                        .bind(email)
                        .fetch_one(&self.pool)
                        .await
                        .map_err(map_sqlx_err)?;
                if exists > 0 {
                    continue;
                }

                let salt = SaltString::generate(&mut OsRng);
                let hash = Argon2::default()
                    .hash_password(default_pass.as_bytes(), &salt)
                    .map_err(|e| AppError::Internal(format!("Password hash error: {}", e)))?
                    .to_string();

                sqlx::query(
                    "INSERT INTO users (id, email, display_name, password_hash, role, is_active, created_at, updated_at)
                     VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
                )
                .bind(id)
                .bind(email)
                .bind(name)
                .bind(hash)
                .bind(role)
                .bind(true)
                .bind(now)
                .bind(now)
                .execute(&self.pool)
                .await
                .map_err(map_sqlx_err)?;
            }
        }

        let cfg_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM config_definitions")
            .fetch_one(&self.pool)
            .await
            .map_err(map_sqlx_err)?;

        if cfg_count == 0 {
            let in_mem = crate::repositories::in_memory::InMemoryStore::new(250, 0.0);
            let defs = in_mem.all_active_definitions().await?;
            for d in defs {
                self.create_definition(d).await?;
            }
        }

        Ok(())
    }

    pub async fn health_check(&self) -> Result<(), AppError> {
        sqlx::query("SELECT 1")
            .execute(&self.pool)
            .await
            .map_err(|e| {
                AppError::ServiceUnavailable(format!("MySQL health check failed: {}", e))
            })?;
        Ok(())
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

#[async_trait]
impl UserRepository for MySqlDatabase {
    async fn find_user_by_email(&self, email: &str) -> Result<Option<User>, AppError> {
        let row = sqlx::query(
            "SELECT id, email, display_name, password_hash, role, is_active, created_at, updated_at
             FROM users WHERE LOWER(email) = LOWER(?)",
        )
        .bind(email)
        .fetch_optional(&self.pool)
        .await
        .map_err(map_sqlx_err)?;

        Ok(row.map(|r| User {
            id: r.get("id"),
            email: r.get("email"),
            display_name: r.get("display_name"),
            password_hash: r.get("password_hash"),
            role: str_to_enum(r.get::<String, _>("role").as_str(), RoleName::Viewer),
            is_active: r.get("is_active"),
            created_at: r.get("created_at"),
            updated_at: r.get("updated_at"),
        }))
    }

    async fn find_user_by_id(&self, id: &str) -> Result<Option<User>, AppError> {
        let row = sqlx::query(
            "SELECT id, email, display_name, password_hash, role, is_active, created_at, updated_at
             FROM users WHERE id = ?",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(map_sqlx_err)?;

        Ok(row.map(|r| User {
            id: r.get("id"),
            email: r.get("email"),
            display_name: r.get("display_name"),
            password_hash: r.get("password_hash"),
            role: str_to_enum(r.get::<String, _>("role").as_str(), RoleName::Viewer),
            is_active: r.get("is_active"),
            created_at: r.get("created_at"),
            updated_at: r.get("updated_at"),
        }))
    }

    async fn list_users(
        &self,
        query: &PaginationQuery,
    ) -> Result<PaginatedResponse<User>, AppError> {
        let page = query.page();
        let page_size = query.page_size();
        let offset = ((page - 1) * page_size) as i64;
        let search = format!("%{}%", query.search.as_deref().unwrap_or(""));

        let total: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM users WHERE email LIKE ? OR display_name LIKE ?",
        )
        .bind(&search)
        .bind(&search)
        .fetch_one(&self.pool)
        .await
        .map_err(map_sqlx_err)?;

        let rows = sqlx::query(
            "SELECT id, email, display_name, password_hash, role, is_active, created_at, updated_at
             FROM users WHERE email LIKE ? OR display_name LIKE ?
             ORDER BY created_at DESC LIMIT ? OFFSET ?",
        )
        .bind(&search)
        .bind(&search)
        .bind(page_size as i64)
        .bind(offset)
        .fetch_all(&self.pool)
        .await
        .map_err(map_sqlx_err)?;

        let items = rows
            .into_iter()
            .map(|r| User {
                id: r.get("id"),
                email: r.get("email"),
                display_name: r.get("display_name"),
                password_hash: r.get("password_hash"),
                role: str_to_enum(r.get::<String, _>("role").as_str(), RoleName::Viewer),
                is_active: r.get("is_active"),
                created_at: r.get("created_at"),
                updated_at: r.get("updated_at"),
            })
            .collect();

        Ok(PaginatedResponse::new(items, total as u64, page, page_size))
    }

    async fn create_user(&self, user: User) -> Result<User, AppError> {
        sqlx::query(
            "INSERT INTO users (id, email, display_name, password_hash, role, is_active, created_at, updated_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(&user.id)
        .bind(&user.email)
        .bind(&user.display_name)
        .bind(&user.password_hash)
        .bind(user.role.as_str())
        .bind(user.is_active)
        .bind(user.created_at)
        .bind(user.updated_at)
        .execute(&self.pool)
        .await
        .map_err(map_sqlx_err)?;
        Ok(user)
    }

    async fn update_user(&self, user: User) -> Result<User, AppError> {
        sqlx::query(
            "UPDATE users SET display_name = ?, role = ?, is_active = ?, updated_at = ? WHERE id = ?",
        )
        .bind(&user.display_name)
        .bind(user.role.as_str())
        .bind(user.is_active)
        .bind(user.updated_at)
        .bind(&user.id)
        .execute(&self.pool)
        .await
        .map_err(map_sqlx_err)?;
        Ok(user)
    }

    async fn create_session(&self, session: AuthSession) -> Result<(), AppError> {
        sqlx::query(
            "INSERT INTO user_sessions (token, user_id, email, role, csrf_token, expires_at, created_at)
             VALUES (?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(&session.token)
        .bind(&session.user_id)
        .bind(&session.email)
        .bind(session.role.as_str())
        .bind(&session.csrf_token)
        .bind(session.expires_at)
        .bind(session.created_at)
        .execute(&self.pool)
        .await
        .map_err(map_sqlx_err)?;
        Ok(())
    }

    async fn get_session(&self, token: &str) -> Result<Option<AuthSession>, AppError> {
        let row = sqlx::query(
            "SELECT token, user_id, email, role, csrf_token, expires_at, created_at
             FROM user_sessions WHERE token = ?",
        )
        .bind(token)
        .fetch_optional(&self.pool)
        .await
        .map_err(map_sqlx_err)?;

        Ok(row.map(|r| AuthSession {
            token: r.get("token"),
            user_id: r.get("user_id"),
            email: r.get("email"),
            role: str_to_enum(r.get::<String, _>("role").as_str(), RoleName::Viewer),
            csrf_token: r.get("csrf_token"),
            expires_at: r.get("expires_at"),
            created_at: r.get("created_at"),
        }))
    }

    async fn delete_session(&self, token: &str) -> Result<(), AppError> {
        sqlx::query("DELETE FROM user_sessions WHERE token = ?")
            .bind(token)
            .execute(&self.pool)
            .await
            .map_err(map_sqlx_err)?;
        Ok(())
    }
}

fn row_to_config_def(r: sqlx::mysql::MySqlRow) -> ConfigDefinition {
    ConfigDefinition {
        id: r.get("id"),
        key: r.get("param_key"),
        display_name: r.get("display_name"),
        description: r.get("description"),
        category: r.get("category"),
        data_type: str_to_enum(
            r.get::<String, _>("data_type").as_str(),
            ConfigDataType::String,
        ),
        default_value: r.get("default_value"),
        validation_rules: r.get("validation_rules"),
        is_required: r.get("is_required"),
        is_sensitive: r.get("is_sensitive"),
        requires_restart: r.get("requires_restart"),
        risk_level: str_to_enum(r.get::<String, _>("risk_level").as_str(), RiskLevel::Low),
        min_app_version_code: r.get("min_app_version_code"),
        is_active: r.get("is_active"),
        version: r.get("version"),
        created_by: r.get("created_by"),
        updated_by: r.get("updated_by"),
        created_at: r.get("created_at"),
        updated_at: r.get("updated_at"),
    }
}

#[async_trait]
impl ConfigurationRepository for MySqlDatabase {
    async fn list_definitions(
        &self,
        query: &PaginationQuery,
        category: Option<String>,
        active_only: Option<bool>,
    ) -> Result<PaginatedResponse<ConfigDefinition>, AppError> {
        let page = query.page();
        let page_size = query.page_size();
        let offset = ((page - 1) * page_size) as i64;
        let search = format!("%{}%", query.search.as_deref().unwrap_or(""));
        let cat_filter = category.unwrap_or_default();
        let only_active = active_only.unwrap_or(false);

        let rows = sqlx::query(
            "SELECT * FROM config_definitions
             WHERE (param_key LIKE ? OR display_name LIKE ? OR category LIKE ?)
               AND (? = '' OR category = ?)
               AND (? = FALSE OR is_active = TRUE)
             ORDER BY param_key ASC LIMIT ? OFFSET ?",
        )
        .bind(&search)
        .bind(&search)
        .bind(&search)
        .bind(&cat_filter)
        .bind(&cat_filter)
        .bind(only_active)
        .bind(page_size as i64)
        .bind(offset)
        .fetch_all(&self.pool)
        .await
        .map_err(map_sqlx_err)?;

        let total: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM config_definitions
             WHERE (param_key LIKE ? OR display_name LIKE ? OR category LIKE ?)
               AND (? = '' OR category = ?)
               AND (? = FALSE OR is_active = TRUE)",
        )
        .bind(&search)
        .bind(&search)
        .bind(&search)
        .bind(&cat_filter)
        .bind(&cat_filter)
        .bind(only_active)
        .fetch_one(&self.pool)
        .await
        .map_err(map_sqlx_err)?;

        Ok(PaginatedResponse::new(
            rows.into_iter().map(row_to_config_def).collect(),
            total as u64,
            page,
            page_size,
        ))
    }

    async fn get_definition_by_id(&self, id: &str) -> Result<Option<ConfigDefinition>, AppError> {
        let row = sqlx::query("SELECT * FROM config_definitions WHERE id = ?")
            .bind(id)
            .fetch_optional(&self.pool)
            .await
            .map_err(map_sqlx_err)?;
        Ok(row.map(row_to_config_def))
    }

    async fn get_definition_by_key(&self, key: &str) -> Result<Option<ConfigDefinition>, AppError> {
        let row = sqlx::query("SELECT * FROM config_definitions WHERE param_key = ?")
            .bind(key)
            .fetch_optional(&self.pool)
            .await
            .map_err(map_sqlx_err)?;
        Ok(row.map(row_to_config_def))
    }

    async fn create_definition(&self, def: ConfigDefinition) -> Result<ConfigDefinition, AppError> {
        sqlx::query(
            "INSERT INTO config_definitions
             (id, param_key, display_name, description, category, data_type, default_value, validation_rules,
              is_required, is_sensitive, requires_restart, risk_level, min_app_version_code, is_active, version,
              created_by, updated_by, created_at, updated_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(&def.id)
        .bind(&def.key)
        .bind(&def.display_name)
        .bind(&def.description)
        .bind(&def.category)
        .bind(enum_to_str(&def.data_type))
        .bind(&def.default_value)
        .bind(&def.validation_rules)
        .bind(def.is_required)
        .bind(def.is_sensitive)
        .bind(def.requires_restart)
        .bind(enum_to_str(&def.risk_level))
        .bind(def.min_app_version_code)
        .bind(def.is_active)
        .bind(def.version)
        .bind(&def.created_by)
        .bind(&def.updated_by)
        .bind(def.created_at)
        .bind(def.updated_at)
        .execute(&self.pool)
        .await
        .map_err(map_sqlx_err)?;
        Ok(def)
    }

    async fn update_definition(&self, def: ConfigDefinition) -> Result<ConfigDefinition, AppError> {
        sqlx::query(
            "UPDATE config_definitions SET display_name = ?, description = ?, category = ?, default_value = ?,
             is_active = ?, requires_restart = ?, risk_level = ?, version = ?, updated_by = ?, updated_at = ?
             WHERE id = ?",
        )
        .bind(&def.display_name)
        .bind(&def.description)
        .bind(&def.category)
        .bind(&def.default_value)
        .bind(def.is_active)
        .bind(def.requires_restart)
        .bind(enum_to_str(&def.risk_level))
        .bind(def.version)
        .bind(&def.updated_by)
        .bind(def.updated_at)
        .bind(&def.id)
        .execute(&self.pool)
        .await
        .map_err(map_sqlx_err)?;
        Ok(def)
    }

    async fn delete_definition(&self, id: &str) -> Result<(), AppError> {
        let res = sqlx::query("DELETE FROM config_definitions WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(map_sqlx_err)?;
        if res.rows_affected() == 0 {
            return Err(AppError::NotFound(format!(
                "Configuration '{}' not found",
                id
            )));
        }
        Ok(())
    }

    async fn all_active_definitions(&self) -> Result<Vec<ConfigDefinition>, AppError> {
        let rows = sqlx::query("SELECT * FROM config_definitions WHERE is_active = TRUE")
            .fetch_all(&self.pool)
            .await
            .map_err(map_sqlx_err)?;
        Ok(rows.into_iter().map(row_to_config_def).collect())
    }
}

#[async_trait]
impl ProfileRepository for MySqlDatabase {
    async fn list_profiles(
        &self,
        query: &PaginationQuery,
    ) -> Result<PaginatedResponse<ConfigProfile>, AppError> {
        let page = query.page();
        let page_size = query.page_size();
        let offset = ((page - 1) * page_size) as i64;
        let search = format!("%{}%", query.search.as_deref().unwrap_or(""));

        let total: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM config_profiles WHERE name LIKE ? OR description LIKE ?",
        )
        .bind(&search)
        .bind(&search)
        .fetch_one(&self.pool)
        .await
        .map_err(map_sqlx_err)?;

        let rows = sqlx::query(
            "SELECT * FROM config_profiles WHERE name LIKE ? OR description LIKE ?
             ORDER BY updated_at DESC LIMIT ? OFFSET ?",
        )
        .bind(&search)
        .bind(&search)
        .bind(page_size as i64)
        .bind(offset)
        .fetch_all(&self.pool)
        .await
        .map_err(map_sqlx_err)?;

        let mut items = Vec::with_capacity(rows.len());
        for r in rows {
            let pid: String = r.get("id");
            let val_rows = sqlx::query(
                "SELECT param_key, param_value FROM config_profile_values WHERE profile_id = ?",
            )
            .bind(&pid)
            .fetch_all(&self.pool)
            .await
            .map_err(map_sqlx_err)?;
            let mut values = serde_json::Map::new();
            for vr in val_rows {
                values.insert(vr.get("param_key"), vr.get("param_value"));
            }
            items.push(ConfigProfile {
                id: pid,
                name: r.get("name"),
                description: r.get("description"),
                status: str_to_enum(r.get::<String, _>("status").as_str(), ProfileStatus::Draft),
                current_revision: r.get("current_revision"),
                values,
                created_by: r.get("created_by"),
                updated_by: r.get("updated_by"),
                created_at: r.get("created_at"),
                updated_at: r.get("updated_at"),
            });
        }

        Ok(PaginatedResponse::new(items, total as u64, page, page_size))
    }

    async fn get_profile(&self, id: &str) -> Result<Option<ConfigProfile>, AppError> {
        let row = sqlx::query("SELECT * FROM config_profiles WHERE id = ?")
            .bind(id)
            .fetch_optional(&self.pool)
            .await
            .map_err(map_sqlx_err)?;
        let Some(r) = row else {
            return Ok(None);
        };
        let val_rows = sqlx::query(
            "SELECT param_key, param_value FROM config_profile_values WHERE profile_id = ?",
        )
        .bind(id)
        .fetch_all(&self.pool)
        .await
        .map_err(map_sqlx_err)?;
        let mut values = serde_json::Map::new();
        for vr in val_rows {
            values.insert(vr.get("param_key"), vr.get("param_value"));
        }
        Ok(Some(ConfigProfile {
            id: r.get("id"),
            name: r.get("name"),
            description: r.get("description"),
            status: str_to_enum(r.get::<String, _>("status").as_str(), ProfileStatus::Draft),
            current_revision: r.get("current_revision"),
            values,
            created_by: r.get("created_by"),
            updated_by: r.get("updated_by"),
            created_at: r.get("created_at"),
            updated_at: r.get("updated_at"),
        }))
    }

    async fn create_profile(&self, profile: ConfigProfile) -> Result<ConfigProfile, AppError> {
        let mut tx = self.pool.begin().await.map_err(map_sqlx_err)?;
        sqlx::query(
            "INSERT INTO config_profiles (id, name, description, status, current_revision, created_by, updated_by, created_at, updated_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(&profile.id)
        .bind(&profile.name)
        .bind(&profile.description)
        .bind(enum_to_str(&profile.status))
        .bind(profile.current_revision)
        .bind(&profile.created_by)
        .bind(&profile.updated_by)
        .bind(profile.created_at)
        .bind(profile.updated_at)
        .execute(&mut *tx)
        .await
        .map_err(map_sqlx_err)?;

        for (k, v) in &profile.values {
            sqlx::query(
                "INSERT INTO config_profile_values (profile_id, param_key, param_value, updated_at) VALUES (?, ?, ?, ?)",
            )
            .bind(&profile.id)
            .bind(k)
            .bind(v)
            .bind(profile.updated_at)
            .execute(&mut *tx)
            .await
            .map_err(map_sqlx_err)?;
        }
        tx.commit().await.map_err(map_sqlx_err)?;
        Ok(profile)
    }

    async fn update_profile(&self, profile: ConfigProfile) -> Result<ConfigProfile, AppError> {
        let mut tx = self.pool.begin().await.map_err(map_sqlx_err)?;
        sqlx::query(
            "UPDATE config_profiles SET name = ?, description = ?, status = ?, current_revision = ?, updated_by = ?, updated_at = ? WHERE id = ?",
        )
        .bind(&profile.name)
        .bind(&profile.description)
        .bind(enum_to_str(&profile.status))
        .bind(profile.current_revision)
        .bind(&profile.updated_by)
        .bind(profile.updated_at)
        .bind(&profile.id)
        .execute(&mut *tx)
        .await
        .map_err(map_sqlx_err)?;

        sqlx::query("DELETE FROM config_profile_values WHERE profile_id = ?")
            .bind(&profile.id)
            .execute(&mut *tx)
            .await
            .map_err(map_sqlx_err)?;

        for (k, v) in &profile.values {
            sqlx::query(
                "INSERT INTO config_profile_values (profile_id, param_key, param_value, updated_at) VALUES (?, ?, ?, ?)",
            )
            .bind(&profile.id)
            .bind(k)
            .bind(v)
            .bind(profile.updated_at)
            .execute(&mut *tx)
            .await
            .map_err(map_sqlx_err)?;
        }
        tx.commit().await.map_err(map_sqlx_err)?;
        Ok(profile)
    }

    async fn list_revisions(
        &self,
        query: &PaginationQuery,
        profile_id: Option<String>,
    ) -> Result<PaginatedResponse<ConfigRevision>, AppError> {
        let page = query.page();
        let page_size = query.page_size();
        let offset = ((page - 1) * page_size) as i64;
        let pid = profile_id.unwrap_or_default();

        let total: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM config_revisions WHERE (? = '' OR profile_id = ?)",
        )
        .bind(&pid)
        .bind(&pid)
        .fetch_one(&self.pool)
        .await
        .map_err(map_sqlx_err)?;

        let rows = sqlx::query(
            "SELECT * FROM config_revisions WHERE (? = '' OR profile_id = ?)
             ORDER BY version_number DESC LIMIT ? OFFSET ?",
        )
        .bind(&pid)
        .bind(&pid)
        .bind(page_size as i64)
        .bind(offset)
        .fetch_all(&self.pool)
        .await
        .map_err(map_sqlx_err)?;

        let items = rows
            .into_iter()
            .map(|r| {
                let changed_json: serde_json::Value = r.get("changed_parameters");
                let changed_parameters: Vec<DiffEntry> =
                    serde_json::from_value(changed_json).unwrap_or_default();
                ConfigRevision {
                    id: r.get("id"),
                    profile_id: r.get("profile_id"),
                    version_number: r.get("version_number"),
                    snapshot: r.get("snapshot"),
                    previous_revision_id: r.get("previous_revision_id"),
                    changed_parameters,
                    created_by: r.get("created_by"),
                    change_reason: r.get("change_reason"),
                    deployment_target_summary: r.get("deployment_target_summary"),
                    checksum: r.get("checksum"),
                    created_at: r.get("created_at"),
                }
            })
            .collect();

        Ok(PaginatedResponse::new(items, total as u64, page, page_size))
    }

    async fn get_revision(&self, id: &str) -> Result<Option<ConfigRevision>, AppError> {
        let row = sqlx::query("SELECT * FROM config_revisions WHERE id = ?")
            .bind(id)
            .fetch_optional(&self.pool)
            .await
            .map_err(map_sqlx_err)?;
        Ok(row.map(|r| {
            let changed_json: serde_json::Value = r.get("changed_parameters");
            let changed_parameters: Vec<DiffEntry> =
                serde_json::from_value(changed_json).unwrap_or_default();
            ConfigRevision {
                id: r.get("id"),
                profile_id: r.get("profile_id"),
                version_number: r.get("version_number"),
                snapshot: r.get("snapshot"),
                previous_revision_id: r.get("previous_revision_id"),
                changed_parameters,
                created_by: r.get("created_by"),
                change_reason: r.get("change_reason"),
                deployment_target_summary: r.get("deployment_target_summary"),
                checksum: r.get("checksum"),
                created_at: r.get("created_at"),
            }
        }))
    }

    async fn next_revision_number(&self) -> Result<i64, AppError> {
        let max_v: Option<i64> =
            sqlx::query_scalar("SELECT MAX(version_number) FROM config_revisions")
                .fetch_one(&self.pool)
                .await
                .map_err(map_sqlx_err)?;
        Ok(max_v.unwrap_or(0) + 1)
    }

    async fn create_revision(&self, rev: ConfigRevision) -> Result<ConfigRevision, AppError> {
        let changed_val =
            serde_json::to_value(&rev.changed_parameters).unwrap_or(serde_json::json!([]));
        sqlx::query(
            "INSERT INTO config_revisions
             (id, profile_id, version_number, snapshot, previous_revision_id, changed_parameters,
              created_by, change_reason, deployment_target_summary, checksum, created_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(&rev.id)
        .bind(&rev.profile_id)
        .bind(rev.version_number)
        .bind(&rev.snapshot)
        .bind(&rev.previous_revision_id)
        .bind(changed_val)
        .bind(&rev.created_by)
        .bind(&rev.change_reason)
        .bind(&rev.deployment_target_summary)
        .bind(&rev.checksum)
        .bind(rev.created_at)
        .execute(&self.pool)
        .await
        .map_err(map_sqlx_err)?;
        Ok(rev)
    }
}

impl MySqlDatabase {
    async fn hydrate_device(&self, r: sqlx::mysql::MySqlRow) -> Result<Device, AppError> {
        let device_id: String = r.get("device_id");
        let group_ids: Vec<String> =
            sqlx::query_scalar("SELECT group_id FROM device_group_members WHERE device_id = ?")
                .bind(&device_id)
                .fetch_all(&self.pool)
                .await
                .map_err(map_sqlx_err)?;

        let tags: Vec<String> =
            sqlx::query_scalar("SELECT tag FROM device_tags WHERE device_id = ?")
                .bind(&device_id)
                .fetch_all(&self.pool)
                .await
                .map_err(map_sqlx_err)?;

        Ok(Device {
            id: r.get("id"),
            device_id,
            name: r.get("name"),
            model: r.get("model"),
            manufacturer: r.get("manufacturer"),
            android_version: r.get("android_version"),
            app_version: r.get("app_version"),
            app_version_code: r.get("app_version_code"),
            location: r.get("location"),
            ip_address: r.get("ip_address"),
            tags,
            group_ids,
            connection_status: str_to_enum(
                r.get::<String, _>("connection_status").as_str(),
                ConnectionStatus::Unknown,
            ),
            sync_status: str_to_enum(
                r.get::<String, _>("sync_status").as_str(),
                SyncStatus::Unknown,
            ),
            desired_version: r.get("desired_version"),
            reported_version: r.get("reported_version"),
            last_seen_at: r.get("last_seen_at"),
            last_config_sync_at: r.get("last_config_sync_at"),
            is_active: r.get("is_active"),
            is_simulated: r.get("is_simulated"),
            registered_at: r.get("registered_at"),
            updated_at: r.get("updated_at"),
        })
    }
}

#[async_trait]
impl DeviceRepository for MySqlDatabase {
    async fn active_device_token_hash(&self, device_id: &str) -> Result<Option<String>, AppError> {
        sqlx::query_scalar::<_, String>(
            "SELECT c.token_hash FROM device_credentials c JOIN devices d ON d.device_id = c.device_id WHERE c.device_id = ? AND d.is_active = TRUE AND d.is_simulated = FALSE AND c.is_revoked = FALSE AND (c.expires_at IS NULL OR c.expires_at > UTC_TIMESTAMP(6))"
        )
        .bind(device_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(map_sqlx_err)
    }

    async fn list_devices(
        &self,
        query: &PaginationQuery,
        status: Option<ConnectionStatus>,
        sync_status: Option<SyncStatus>,
        group_id: Option<String>,
        simulated_only: Option<bool>,
    ) -> Result<PaginatedResponse<Device>, AppError> {
        let page = query.page();
        let page_size = query.page_size();
        let offset = ((page - 1) * page_size) as i64;
        let search = format!("%{}%", query.search.as_deref().unwrap_or(""));
        let conn_str = status.as_ref().map(enum_to_str).unwrap_or_default();
        let sync_str = sync_status.as_ref().map(enum_to_str).unwrap_or_default();
        let gid = group_id.unwrap_or_default();
        let sim_filter: i8 = match simulated_only {
            Some(true) => 1,
            Some(false) => 0,
            None => -1,
        };

        let total: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM devices d
             WHERE (d.device_id LIKE ? OR d.name LIKE ? OR d.model LIKE ? OR d.location LIKE ?)
               AND (? = '' OR d.connection_status = ?)
               AND (? = '' OR d.sync_status = ?)
               AND (? = -1 OR d.is_simulated = ?)
               AND (? = '' OR EXISTS (SELECT 1 FROM device_group_members m WHERE m.device_id = d.device_id AND m.group_id = ?))",
        )
        .bind(&search)
        .bind(&search)
        .bind(&search)
        .bind(&search)
        .bind(&conn_str)
        .bind(&conn_str)
        .bind(&sync_str)
        .bind(&sync_str)
        .bind(sim_filter)
        .bind(sim_filter == 1)
        .bind(&gid)
        .bind(&gid)
        .fetch_one(&self.pool)
        .await
        .map_err(map_sqlx_err)?;

        let rows = sqlx::query(
            "SELECT d.* FROM devices d
             WHERE (d.device_id LIKE ? OR d.name LIKE ? OR d.model LIKE ? OR d.location LIKE ?)
               AND (? = '' OR d.connection_status = ?)
               AND (? = '' OR d.sync_status = ?)
               AND (? = -1 OR d.is_simulated = ?)
               AND (? = '' OR EXISTS (SELECT 1 FROM device_group_members m WHERE m.device_id = d.device_id AND m.group_id = ?))
             ORDER BY d.registered_at DESC LIMIT ? OFFSET ?",
        )
        .bind(&search)
        .bind(&search)
        .bind(&search)
        .bind(&search)
        .bind(&conn_str)
        .bind(&conn_str)
        .bind(&sync_str)
        .bind(&sync_str)
        .bind(sim_filter)
        .bind(sim_filter == 1)
        .bind(&gid)
        .bind(&gid)
        .bind(page_size as i64)
        .bind(offset)
        .fetch_all(&self.pool)
        .await
        .map_err(map_sqlx_err)?;

        let mut items = Vec::with_capacity(rows.len());
        for r in rows {
            items.push(self.hydrate_device(r).await?);
        }

        Ok(PaginatedResponse::new(items, total as u64, page, page_size))
    }

    async fn all_devices(&self) -> Result<Vec<Device>, AppError> {
        let rows = sqlx::query("SELECT * FROM devices ORDER BY registered_at DESC")
            .fetch_all(&self.pool)
            .await
            .map_err(map_sqlx_err)?;
        let mut out = Vec::with_capacity(rows.len());
        for r in rows {
            out.push(self.hydrate_device(r).await?);
        }
        Ok(out)
    }

    async fn get_device(&self, id_or_device_id: &str) -> Result<Option<Device>, AppError> {
        let row = sqlx::query("SELECT * FROM devices WHERE device_id = ? OR id = ? LIMIT 1")
            .bind(id_or_device_id)
            .bind(id_or_device_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(map_sqlx_err)?;
        match row {
            Some(r) => Ok(Some(self.hydrate_device(r).await?)),
            None => Ok(None),
        }
    }

    async fn create_device(&self, device: Device) -> Result<Device, AppError> {
        let mut tx = self.pool.begin().await.map_err(map_sqlx_err)?;
        sqlx::query(
            "INSERT INTO devices
             (id, device_id, name, model, manufacturer, android_version, app_version, app_version_code,
              location, ip_address, connection_status, sync_status, desired_version, reported_version,
              last_seen_at, last_config_sync_at, is_active, is_simulated, registered_at, updated_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(&device.id)
        .bind(&device.device_id)
        .bind(&device.name)
        .bind(&device.model)
        .bind(&device.manufacturer)
        .bind(&device.android_version)
        .bind(&device.app_version)
        .bind(device.app_version_code)
        .bind(&device.location)
        .bind(&device.ip_address)
        .bind(enum_to_str(&device.connection_status))
        .bind(enum_to_str(&device.sync_status))
        .bind(device.desired_version)
        .bind(device.reported_version)
        .bind(device.last_seen_at)
        .bind(device.last_config_sync_at)
        .bind(device.is_active)
        .bind(device.is_simulated)
        .bind(device.registered_at)
        .bind(device.updated_at)
        .execute(&mut *tx)
        .await
        .map_err(map_sqlx_err)?;

        for tag in &device.tags {
            sqlx::query("INSERT IGNORE INTO device_tags (device_id, tag) VALUES (?, ?)")
                .bind(&device.device_id)
                .bind(tag)
                .execute(&mut *tx)
                .await
                .map_err(map_sqlx_err)?;
        }
        tx.commit().await.map_err(map_sqlx_err)?;
        Ok(device)
    }

    async fn create_devices_batch(&self, devices: Vec<Device>) -> Result<Vec<Device>, AppError> {
        let mut out = Vec::with_capacity(devices.len());
        for d in devices {
            out.push(self.create_device(d).await?);
        }
        Ok(out)
    }

    async fn update_device(&self, device: Device) -> Result<Device, AppError> {
        sqlx::query(
            "UPDATE devices SET name = ?, location = ?, app_version = ?, app_version_code = ?,
             connection_status = ?, sync_status = ?, desired_version = ?, reported_version = ?,
             last_seen_at = ?, last_config_sync_at = ?, is_active = ?, updated_at = ?
             WHERE device_id = ?",
        )
        .bind(&device.name)
        .bind(&device.location)
        .bind(&device.app_version)
        .bind(device.app_version_code)
        .bind(enum_to_str(&device.connection_status))
        .bind(enum_to_str(&device.sync_status))
        .bind(device.desired_version)
        .bind(device.reported_version)
        .bind(device.last_seen_at)
        .bind(device.last_config_sync_at)
        .bind(device.is_active)
        .bind(device.updated_at)
        .bind(&device.device_id)
        .execute(&self.pool)
        .await
        .map_err(map_sqlx_err)?;
        Ok(device)
    }

    async fn delete_device(&self, id_or_device_id: &str) -> Result<(), AppError> {
        let res = sqlx::query("DELETE FROM devices WHERE device_id = ? OR id = ?")
            .bind(id_or_device_id)
            .bind(id_or_device_id)
            .execute(&self.pool)
            .await
            .map_err(map_sqlx_err)?;
        if res.rows_affected() == 0 {
            return Err(AppError::NotFound(format!(
                "Device '{}' not found",
                id_or_device_id
            )));
        }
        Ok(())
    }

    async fn get_desired_config(
        &self,
        device_id: &str,
    ) -> Result<Option<DeviceConfigDesired>, AppError> {
        let row = sqlx::query("SELECT * FROM device_config_desired WHERE device_id = ?")
            .bind(device_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(map_sqlx_err)?;
        Ok(row.map(|r| DeviceConfigDesired {
            device_id: r.get("device_id"),
            revision_id: r.get("revision_id"),
            version_number: r.get("version_number"),
            config_snapshot: r.get("config_snapshot"),
            checksum: r.get("checksum"),
            updated_at: r.get("updated_at"),
        }))
    }

    async fn upsert_desired_config(&self, desired: DeviceConfigDesired) -> Result<(), AppError> {
        sqlx::query(
            "INSERT INTO device_config_desired (device_id, revision_id, version_number, config_snapshot, checksum, updated_at)
             VALUES (?, ?, ?, ?, ?, ?)
             ON DUPLICATE KEY UPDATE revision_id = VALUES(revision_id), version_number = VALUES(version_number),
             config_snapshot = VALUES(config_snapshot), checksum = VALUES(checksum), updated_at = VALUES(updated_at)",
        )
        .bind(&desired.device_id)
        .bind(&desired.revision_id)
        .bind(desired.version_number)
        .bind(&desired.config_snapshot)
        .bind(&desired.checksum)
        .bind(desired.updated_at)
        .execute(&self.pool)
        .await
        .map_err(map_sqlx_err)?;
        Ok(())
    }

    async fn get_reported_config(
        &self,
        device_id: &str,
    ) -> Result<Option<DeviceConfigReported>, AppError> {
        let row = sqlx::query("SELECT * FROM device_config_reported WHERE device_id = ?")
            .bind(device_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(map_sqlx_err)?;
        Ok(row.map(|r| DeviceConfigReported {
            device_id: r.get("device_id"),
            version_number: r.get("version_number"),
            config_snapshot: r.get("config_snapshot"),
            checksum: r.get("checksum"),
            status: str_to_enum(r.get::<String, _>("status").as_str(), SyncStatus::Unknown),
            last_error: r.get("last_error"),
            reported_at: r.get("reported_at"),
        }))
    }

    async fn upsert_reported_config(&self, reported: DeviceConfigReported) -> Result<(), AppError> {
        sqlx::query(
            "INSERT INTO device_config_reported (device_id, version_number, config_snapshot, checksum, status, last_error, reported_at)
             VALUES (?, ?, ?, ?, ?, ?, ?)
             ON DUPLICATE KEY UPDATE version_number = VALUES(version_number), config_snapshot = VALUES(config_snapshot),
             checksum = VALUES(checksum), status = VALUES(status), last_error = VALUES(last_error), reported_at = VALUES(reported_at)",
        )
        .bind(&reported.device_id)
        .bind(reported.version_number)
        .bind(&reported.config_snapshot)
        .bind(&reported.checksum)
        .bind(enum_to_str(&reported.status))
        .bind(&reported.last_error)
        .bind(reported.reported_at)
        .execute(&self.pool)
        .await
        .map_err(map_sqlx_err)?;
        Ok(())
    }

    async fn add_device_activity(&self, entry: DeviceActivityEntry) -> Result<(), AppError> {
        sqlx::query(
            "INSERT INTO device_activities (id, device_id, event_type, message, simulated, created_at)
             VALUES (?, ?, ?, ?, ?, ?)",
        )
        .bind(&entry.id)
        .bind(&entry.device_id)
        .bind(&entry.event_type)
        .bind(&entry.message)
        .bind(entry.simulated)
        .bind(entry.created_at)
        .execute(&self.pool)
        .await
        .map_err(map_sqlx_err)?;
        Ok(())
    }

    async fn list_device_activities(
        &self,
        device_id: &str,
        limit: usize,
    ) -> Result<Vec<DeviceActivityEntry>, AppError> {
        let rows = sqlx::query(
            "SELECT * FROM device_activities WHERE device_id = ? ORDER BY created_at DESC LIMIT ?",
        )
        .bind(device_id)
        .bind(limit as i64)
        .fetch_all(&self.pool)
        .await
        .map_err(map_sqlx_err)?;
        Ok(rows
            .into_iter()
            .map(|r| DeviceActivityEntry {
                id: r.get("id"),
                device_id: r.get("device_id"),
                event_type: r.get("event_type"),
                message: r.get("message"),
                simulated: r.get("simulated"),
                created_at: r.get("created_at"),
            })
            .collect())
    }

    async fn list_groups(
        &self,
        query: &PaginationQuery,
    ) -> Result<PaginatedResponse<DeviceGroup>, AppError> {
        let page = query.page();
        let page_size = query.page_size();
        let offset = ((page - 1) * page_size) as i64;
        let search = format!("%{}%", query.search.as_deref().unwrap_or(""));

        let total: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM device_groups WHERE name LIKE ? OR description LIKE ?",
        )
        .bind(&search)
        .bind(&search)
        .fetch_one(&self.pool)
        .await
        .map_err(map_sqlx_err)?;

        let rows = sqlx::query(
            "SELECT * FROM device_groups WHERE name LIKE ? OR description LIKE ?
             ORDER BY created_at DESC LIMIT ? OFFSET ?",
        )
        .bind(&search)
        .bind(&search)
        .bind(page_size as i64)
        .bind(offset)
        .fetch_all(&self.pool)
        .await
        .map_err(map_sqlx_err)?;

        let mut items = Vec::with_capacity(rows.len());
        for r in rows {
            let gid: String = r.get("id");
            let members: Vec<String> =
                sqlx::query_scalar("SELECT device_id FROM device_group_members WHERE group_id = ?")
                    .bind(&gid)
                    .fetch_all(&self.pool)
                    .await
                    .map_err(map_sqlx_err)?;
            items.push(DeviceGroup {
                id: gid,
                name: r.get("name"),
                description: r.get("description"),
                group_type: str_to_enum(
                    r.get::<String, _>("group_type").as_str(),
                    GroupType::Custom,
                ),
                member_device_ids: members,
                created_by: r.get("created_by"),
                created_at: r.get("created_at"),
                updated_at: r.get("updated_at"),
            });
        }
        Ok(PaginatedResponse::new(items, total as u64, page, page_size))
    }

    async fn all_groups(&self) -> Result<Vec<DeviceGroup>, AppError> {
        let page = self
            .list_groups(&PaginationQuery {
                page: Some(1),
                page_size: Some(200),
                ..Default::default()
            })
            .await?;
        Ok(page.items)
    }

    async fn get_group(&self, id: &str) -> Result<Option<DeviceGroup>, AppError> {
        let row = sqlx::query("SELECT * FROM device_groups WHERE id = ?")
            .bind(id)
            .fetch_optional(&self.pool)
            .await
            .map_err(map_sqlx_err)?;
        let Some(r) = row else {
            return Ok(None);
        };
        let members: Vec<String> =
            sqlx::query_scalar("SELECT device_id FROM device_group_members WHERE group_id = ?")
                .bind(id)
                .fetch_all(&self.pool)
                .await
                .map_err(map_sqlx_err)?;
        Ok(Some(DeviceGroup {
            id: r.get("id"),
            name: r.get("name"),
            description: r.get("description"),
            group_type: str_to_enum(r.get::<String, _>("group_type").as_str(), GroupType::Custom),
            member_device_ids: members,
            created_by: r.get("created_by"),
            created_at: r.get("created_at"),
            updated_at: r.get("updated_at"),
        }))
    }

    async fn create_group(&self, group: DeviceGroup) -> Result<DeviceGroup, AppError> {
        let mut tx = self.pool.begin().await.map_err(map_sqlx_err)?;
        sqlx::query(
            "INSERT INTO device_groups (id, name, description, group_type, created_by, created_at, updated_at)
             VALUES (?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(&group.id)
        .bind(&group.name)
        .bind(&group.description)
        .bind(enum_to_str(&group.group_type))
        .bind(&group.created_by)
        .bind(group.created_at)
        .bind(group.updated_at)
        .execute(&mut *tx)
        .await
        .map_err(map_sqlx_err)?;

        for did in &group.member_device_ids {
            sqlx::query("INSERT IGNORE INTO device_group_members (group_id, device_id, added_at) VALUES (?, ?, ?)")
                .bind(&group.id)
                .bind(did)
                .bind(group.created_at)
                .execute(&mut *tx)
                .await
                .map_err(map_sqlx_err)?;
        }
        tx.commit().await.map_err(map_sqlx_err)?;
        Ok(group)
    }

    async fn update_group(&self, group: DeviceGroup) -> Result<DeviceGroup, AppError> {
        let mut tx = self.pool.begin().await.map_err(map_sqlx_err)?;
        sqlx::query(
            "UPDATE device_groups SET name = ?, description = ?, updated_at = ? WHERE id = ?",
        )
        .bind(&group.name)
        .bind(&group.description)
        .bind(group.updated_at)
        .bind(&group.id)
        .execute(&mut *tx)
        .await
        .map_err(map_sqlx_err)?;

        sqlx::query("DELETE FROM device_group_members WHERE group_id = ?")
            .bind(&group.id)
            .execute(&mut *tx)
            .await
            .map_err(map_sqlx_err)?;

        for did in &group.member_device_ids {
            sqlx::query("INSERT IGNORE INTO device_group_members (group_id, device_id, added_at) VALUES (?, ?, ?)")
                .bind(&group.id)
                .bind(did)
                .bind(group.updated_at)
                .execute(&mut *tx)
                .await
                .map_err(map_sqlx_err)?;
        }
        tx.commit().await.map_err(map_sqlx_err)?;
        Ok(group)
    }

    async fn delete_group(&self, id: &str) -> Result<(), AppError> {
        let ref_count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM config_assignments a
             JOIN assignment_targets t ON a.id = t.assignment_id
             WHERE a.is_active = TRUE AND a.target_type = 'DEVICE_GROUP' AND t.target_id = ?",
        )
        .bind(id)
        .fetch_one(&self.pool)
        .await
        .map_err(map_sqlx_err)?;

        if ref_count > 0 {
            return Err(AppError::Conflict(
                "Cannot delete device group while active configuration assignments reference it."
                    .to_string(),
            ));
        }
        sqlx::query("DELETE FROM device_groups WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(map_sqlx_err)?;
        Ok(())
    }
}

#[async_trait]
impl AssignmentRepository for MySqlDatabase {
    async fn list_assignments(
        &self,
        query: &PaginationQuery,
    ) -> Result<PaginatedResponse<ConfigAssignment>, AppError> {
        let page = query.page();
        let page_size = query.page_size();
        let offset = ((page - 1) * page_size) as i64;
        let total: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM config_assignments")
            .fetch_one(&self.pool)
            .await
            .map_err(map_sqlx_err)?;

        let rows =
            sqlx::query("SELECT * FROM config_assignments ORDER BY priority DESC LIMIT ? OFFSET ?")
                .bind(page_size as i64)
                .bind(offset)
                .fetch_all(&self.pool)
                .await
                .map_err(map_sqlx_err)?;

        let mut items = Vec::with_capacity(rows.len());
        for r in rows {
            let aid: String = r.get("id");
            let target_ids: Vec<String> = sqlx::query_scalar(
                "SELECT target_id FROM assignment_targets WHERE assignment_id = ?",
            )
            .bind(&aid)
            .fetch_all(&self.pool)
            .await
            .map_err(map_sqlx_err)?;
            let vals_json: serde_json::Value = r.get("config_values");
            items.push(ConfigAssignment {
                id: aid,
                name: r.get("name"),
                description: r.get("description"),
                target_type: str_to_enum(
                    r.get::<String, _>("target_type").as_str(),
                    AssignmentTargetType::AllDevices,
                ),
                target_ids,
                profile_id: r.get("profile_id"),
                config_values: vals_json.as_object().cloned().unwrap_or_default(),
                priority: r.get("priority"),
                is_active: r.get("is_active"),
                created_by: r.get("created_by"),
                created_at: r.get("created_at"),
                updated_at: r.get("updated_at"),
            });
        }
        Ok(PaginatedResponse::new(items, total as u64, page, page_size))
    }

    async fn all_active_assignments(&self) -> Result<Vec<ConfigAssignment>, AppError> {
        let page = self
            .list_assignments(&PaginationQuery {
                page: Some(1),
                page_size: Some(200),
                ..Default::default()
            })
            .await?;
        Ok(page.items.into_iter().filter(|a| a.is_active).collect())
    }

    async fn get_assignment(&self, id: &str) -> Result<Option<ConfigAssignment>, AppError> {
        let all = self.all_active_assignments().await?;
        Ok(all.into_iter().find(|a| a.id == id))
    }

    async fn create_assignment(
        &self,
        assignment: ConfigAssignment,
    ) -> Result<ConfigAssignment, AppError> {
        let mut tx = self.pool.begin().await.map_err(map_sqlx_err)?;
        let vals = serde_json::Value::Object(assignment.config_values.clone());
        sqlx::query(
            "INSERT INTO config_assignments (id, name, description, target_type, profile_id, config_values, priority, is_active, created_by, created_at, updated_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(&assignment.id)
        .bind(&assignment.name)
        .bind(&assignment.description)
        .bind(enum_to_str(&assignment.target_type))
        .bind(&assignment.profile_id)
        .bind(vals)
        .bind(assignment.priority)
        .bind(assignment.is_active)
        .bind(&assignment.created_by)
        .bind(assignment.created_at)
        .bind(assignment.updated_at)
        .execute(&mut *tx)
        .await
        .map_err(map_sqlx_err)?;

        for tid in &assignment.target_ids {
            sqlx::query(
                "INSERT IGNORE INTO assignment_targets (assignment_id, target_id) VALUES (?, ?)",
            )
            .bind(&assignment.id)
            .bind(tid)
            .execute(&mut *tx)
            .await
            .map_err(map_sqlx_err)?;
        }
        tx.commit().await.map_err(map_sqlx_err)?;
        Ok(assignment)
    }

    async fn update_assignment(
        &self,
        assignment: ConfigAssignment,
    ) -> Result<ConfigAssignment, AppError> {
        let vals = serde_json::Value::Object(assignment.config_values.clone());
        sqlx::query(
            "UPDATE config_assignments SET name = ?, description = ?, config_values = ?, priority = ?, is_active = ?, updated_at = ? WHERE id = ?",
        )
        .bind(&assignment.name)
        .bind(&assignment.description)
        .bind(vals)
        .bind(assignment.priority)
        .bind(assignment.is_active)
        .bind(assignment.updated_at)
        .bind(&assignment.id)
        .execute(&self.pool)
        .await
        .map_err(map_sqlx_err)?;
        Ok(assignment)
    }

    async fn delete_assignment(&self, id: &str) -> Result<(), AppError> {
        sqlx::query("DELETE FROM config_assignments WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(map_sqlx_err)?;
        Ok(())
    }
}

fn row_to_deployment(r: sqlx::mysql::MySqlRow) -> Deployment {
    let target_ids: Vec<String> = serde_json::from_value(r.get("target_ids")).unwrap_or_default();
    let target_snapshot_device_ids: Vec<String> =
        serde_json::from_value(r.get("target_snapshot_device_ids")).unwrap_or_default();
    Deployment {
        id: r.get("id"),
        idempotency_key: r.get("idempotency_key"),
        revision_id: r.get("revision_id"),
        version_number: r.get("version_number"),
        target_type: str_to_enum(
            r.get::<String, _>("target_type").as_str(),
            AssignmentTargetType::AllDevices,
        ),
        target_ids,
        target_snapshot_device_ids,
        status: str_to_enum(
            r.get::<String, _>("status").as_str(),
            AggregateDeploymentStatus::InProgress,
        ),
        change_reason: r.get("change_reason"),
        total_targets: r.get::<i64, _>("total_targets") as u64,
        applied_count: r.get::<i64, _>("applied_count") as u64,
        failed_count: r.get::<i64, _>("failed_count") as u64,
        pending_count: r.get::<i64, _>("pending_count") as u64,
        created_by: r.get("created_by"),
        created_at: r.get("created_at"),
        updated_at: r.get("updated_at"),
    }
}

#[async_trait]
impl DeploymentRepository for MySqlDatabase {
    async fn list_deployments(
        &self,
        query: &PaginationQuery,
    ) -> Result<PaginatedResponse<Deployment>, AppError> {
        let page = query.page();
        let page_size = query.page_size();
        let offset = ((page - 1) * page_size) as i64;
        let total: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM deployments")
            .fetch_one(&self.pool)
            .await
            .map_err(map_sqlx_err)?;
        let rows =
            sqlx::query("SELECT * FROM deployments ORDER BY created_at DESC LIMIT ? OFFSET ?")
                .bind(page_size as i64)
                .bind(offset)
                .fetch_all(&self.pool)
                .await
                .map_err(map_sqlx_err)?;
        Ok(PaginatedResponse::new(
            rows.into_iter().map(row_to_deployment).collect(),
            total as u64,
            page,
            page_size,
        ))
    }

    async fn get_deployment(&self, id: &str) -> Result<Option<Deployment>, AppError> {
        let row = sqlx::query("SELECT * FROM deployments WHERE id = ?")
            .bind(id)
            .fetch_optional(&self.pool)
            .await
            .map_err(map_sqlx_err)?;
        Ok(row.map(row_to_deployment))
    }

    async fn find_by_idempotency_key(&self, key: &str) -> Result<Option<Deployment>, AppError> {
        let row = sqlx::query("SELECT * FROM deployments WHERE idempotency_key = ?")
            .bind(key)
            .fetch_optional(&self.pool)
            .await
            .map_err(map_sqlx_err)?;
        Ok(row.map(row_to_deployment))
    }

    async fn create_deployment(
        &self,
        deployment: Deployment,
        targets: Vec<DeploymentTarget>,
        outbox: Vec<OutboxEvent>,
    ) -> Result<Deployment, AppError> {
        let mut tx = self.pool.begin().await.map_err(map_sqlx_err)?;
        sqlx::query(
            "INSERT INTO deployments
             (id, idempotency_key, revision_id, version_number, target_type, target_ids, target_snapshot_device_ids,
              status, change_reason, total_targets, applied_count, failed_count, pending_count, created_by, created_at, updated_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(&deployment.id)
        .bind(&deployment.idempotency_key)
        .bind(&deployment.revision_id)
        .bind(deployment.version_number)
        .bind(enum_to_str(&deployment.target_type))
        .bind(serde_json::to_value(&deployment.target_ids).unwrap_or(serde_json::json!([])))
        .bind(serde_json::to_value(&deployment.target_snapshot_device_ids).unwrap_or(serde_json::json!([])))
        .bind(enum_to_str(&deployment.status))
        .bind(&deployment.change_reason)
        .bind(deployment.total_targets as i64)
        .bind(deployment.applied_count as i64)
        .bind(deployment.failed_count as i64)
        .bind(deployment.pending_count as i64)
        .bind(&deployment.created_by)
        .bind(deployment.created_at)
        .bind(deployment.updated_at)
        .execute(&mut *tx)
        .await
        .map_err(map_sqlx_err)?;

        for t in targets {
            sqlx::query(
                "INSERT INTO deployment_targets
                 (id, deployment_id, device_id, status, correlation_id, attempts, last_error, dispatched_at, acked_at, updated_at)
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
            )
            .bind(&t.id)
            .bind(&t.deployment_id)
            .bind(&t.device_id)
            .bind(enum_to_str(&t.status))
            .bind(&t.correlation_id)
            .bind(t.attempts)
            .bind(&t.last_error)
            .bind(t.dispatched_at)
            .bind(t.acked_at)
            .bind(t.updated_at)
            .execute(&mut *tx)
            .await
            .map_err(map_sqlx_err)?;
        }

        for o in outbox {
            sqlx::query(
                "INSERT INTO outbox_events
                 (id, event_type, aggregate_id, payload, correlation_id, status, retry_count, max_retries, next_retry_at, created_at)
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
            )
            .bind(&o.id)
            .bind(&o.event_type)
            .bind(&o.aggregate_id)
            .bind(&o.payload)
            .bind(&o.correlation_id)
            .bind(enum_to_str(&o.status))
            .bind(o.retry_count)
            .bind(o.max_retries)
            .bind(o.next_retry_at)
            .bind(o.created_at)
            .execute(&mut *tx)
            .await
            .map_err(map_sqlx_err)?;
        }

        tx.commit().await.map_err(map_sqlx_err)?;
        Ok(deployment)
    }

    async fn update_deployment(&self, deployment: Deployment) -> Result<(), AppError> {
        sqlx::query(
            "UPDATE deployments SET status = ?, applied_count = ?, failed_count = ?, pending_count = ?, updated_at = ? WHERE id = ?",
        )
        .bind(enum_to_str(&deployment.status))
        .bind(deployment.applied_count as i64)
        .bind(deployment.failed_count as i64)
        .bind(deployment.pending_count as i64)
        .bind(deployment.updated_at)
        .bind(&deployment.id)
        .execute(&self.pool)
        .await
        .map_err(map_sqlx_err)?;
        Ok(())
    }

    async fn list_deployment_targets(
        &self,
        deployment_id: &str,
        query: &PaginationQuery,
    ) -> Result<PaginatedResponse<DeploymentTarget>, AppError> {
        let page = query.page();
        let page_size = query.page_size();
        let offset = ((page - 1) * page_size) as i64;
        let total: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM deployment_targets WHERE deployment_id = ?")
                .bind(deployment_id)
                .fetch_one(&self.pool)
                .await
                .map_err(map_sqlx_err)?;

        let rows = sqlx::query(
            "SELECT * FROM deployment_targets WHERE deployment_id = ? ORDER BY updated_at DESC LIMIT ? OFFSET ?",
        )
        .bind(deployment_id)
        .bind(page_size as i64)
        .bind(offset)
        .fetch_all(&self.pool)
        .await
        .map_err(map_sqlx_err)?;

        let items = rows
            .into_iter()
            .map(|r| DeploymentTarget {
                id: r.get("id"),
                deployment_id: r.get("deployment_id"),
                device_id: r.get("device_id"),
                status: str_to_enum(
                    r.get::<String, _>("status").as_str(),
                    PerDeviceStatus::Pending,
                ),
                correlation_id: r.get("correlation_id"),
                attempts: r.get("attempts"),
                last_error: r.get("last_error"),
                dispatched_at: r.get("dispatched_at"),
                acked_at: r.get("acked_at"),
                updated_at: r.get("updated_at"),
            })
            .collect();
        Ok(PaginatedResponse::new(items, total as u64, page, page_size))
    }

    async fn list_targets_for_device(
        &self,
        device_id: &str,
    ) -> Result<Vec<DeploymentTarget>, AppError> {
        let rows = sqlx::query(
            "SELECT * FROM deployment_targets WHERE device_id = ? ORDER BY updated_at DESC LIMIT 50",
        )
        .bind(device_id)
        .fetch_all(&self.pool)
        .await
        .map_err(map_sqlx_err)?;
        Ok(rows
            .into_iter()
            .map(|r| DeploymentTarget {
                id: r.get("id"),
                deployment_id: r.get("deployment_id"),
                device_id: r.get("device_id"),
                status: str_to_enum(
                    r.get::<String, _>("status").as_str(),
                    PerDeviceStatus::Pending,
                ),
                correlation_id: r.get("correlation_id"),
                attempts: r.get("attempts"),
                last_error: r.get("last_error"),
                dispatched_at: r.get("dispatched_at"),
                acked_at: r.get("acked_at"),
                updated_at: r.get("updated_at"),
            })
            .collect())
    }

    async fn get_target_by_correlation(
        &self,
        correlation_id: &str,
    ) -> Result<Option<DeploymentTarget>, AppError> {
        let row = sqlx::query("SELECT * FROM deployment_targets WHERE correlation_id = ?")
            .bind(correlation_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(map_sqlx_err)?;
        Ok(row.map(|r| DeploymentTarget {
            id: r.get("id"),
            deployment_id: r.get("deployment_id"),
            device_id: r.get("device_id"),
            status: str_to_enum(
                r.get::<String, _>("status").as_str(),
                PerDeviceStatus::Pending,
            ),
            correlation_id: r.get("correlation_id"),
            attempts: r.get("attempts"),
            last_error: r.get("last_error"),
            dispatched_at: r.get("dispatched_at"),
            acked_at: r.get("acked_at"),
            updated_at: r.get("updated_at"),
        }))
    }

    async fn update_deployment_target(&self, target: DeploymentTarget) -> Result<(), AppError> {
        sqlx::query(
            "UPDATE deployment_targets SET status = ?, attempts = ?, last_error = ?, dispatched_at = ?, acked_at = ?, updated_at = ? WHERE id = ?",
        )
        .bind(enum_to_str(&target.status))
        .bind(target.attempts)
        .bind(&target.last_error)
        .bind(target.dispatched_at)
        .bind(target.acked_at)
        .bind(target.updated_at)
        .bind(&target.id)
        .execute(&self.pool)
        .await
        .map_err(map_sqlx_err)?;
        Ok(())
    }

    async fn add_deployment_event(&self, event: DeploymentEvent) -> Result<(), AppError> {
        sqlx::query(
            "INSERT INTO deployment_events (id, deployment_id, device_id, status, correlation_id, message, simulated, created_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(&event.id)
        .bind(&event.deployment_id)
        .bind(&event.device_id)
        .bind(enum_to_str(&event.status))
        .bind(&event.correlation_id)
        .bind(&event.message)
        .bind(event.simulated)
        .bind(event.created_at)
        .execute(&self.pool)
        .await
        .map_err(map_sqlx_err)?;
        Ok(())
    }

    async fn list_deployment_events(
        &self,
        deployment_id: &str,
    ) -> Result<Vec<DeploymentEvent>, AppError> {
        let rows = sqlx::query(
            "SELECT * FROM deployment_events WHERE deployment_id = ? ORDER BY created_at ASC",
        )
        .bind(deployment_id)
        .fetch_all(&self.pool)
        .await
        .map_err(map_sqlx_err)?;
        Ok(rows
            .into_iter()
            .map(|r| DeploymentEvent {
                id: r.get("id"),
                deployment_id: r.get("deployment_id"),
                device_id: r.get("device_id"),
                status: str_to_enum(
                    r.get::<String, _>("status").as_str(),
                    PerDeviceStatus::Pending,
                ),
                correlation_id: r.get("correlation_id"),
                message: r.get("message"),
                simulated: r.get("simulated"),
                created_at: r.get("created_at"),
            })
            .collect())
    }

    async fn list_pending_outbox(&self, limit: usize) -> Result<Vec<OutboxEvent>, AppError> {
        let now = Utc::now();
        let rows = sqlx::query(
            "SELECT * FROM outbox_events WHERE status = 'PENDING' AND next_retry_at <= ? ORDER BY created_at ASC LIMIT ?",
        )
        .bind(now)
        .bind(limit as i64)
        .fetch_all(&self.pool)
        .await
        .map_err(map_sqlx_err)?;
        Ok(rows
            .into_iter()
            .map(|r| OutboxEvent {
                id: r.get("id"),
                event_type: r.get("event_type"),
                aggregate_id: r.get("aggregate_id"),
                payload: r.get("payload"),
                correlation_id: r.get("correlation_id"),
                status: str_to_enum(r.get::<String, _>("status").as_str(), OutboxStatus::Pending),
                retry_count: r.get("retry_count"),
                max_retries: r.get("max_retries"),
                next_retry_at: r.get("next_retry_at"),
                created_at: r.get("created_at"),
            })
            .collect())
    }

    async fn update_outbox_event(&self, event: OutboxEvent) -> Result<(), AppError> {
        sqlx::query(
            "UPDATE outbox_events SET status = ?, retry_count = ?, next_retry_at = ? WHERE id = ?",
        )
        .bind(enum_to_str(&event.status))
        .bind(event.retry_count)
        .bind(event.next_retry_at)
        .bind(&event.id)
        .execute(&self.pool)
        .await
        .map_err(map_sqlx_err)?;
        Ok(())
    }

    async fn recalculate_deployment_counts(
        &self,
        deployment_id: &str,
    ) -> Result<Option<Deployment>, AppError> {
        let Some(mut dep) = self.get_deployment(deployment_id).await? else {
            return Ok(None);
        };
        let applied: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM deployment_targets WHERE deployment_id = ? AND status = 'APPLIED'",
        )
        .bind(deployment_id)
        .fetch_one(&self.pool)
        .await
        .map_err(map_sqlx_err)?;
        let failed: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM deployment_targets WHERE deployment_id = ? AND status IN ('FAILED', 'TIMED_OUT')",
        )
        .bind(deployment_id)
        .fetch_one(&self.pool)
        .await
        .map_err(map_sqlx_err)?;
        let pending: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM deployment_targets WHERE deployment_id = ? AND status IN ('PENDING', 'DISPATCHED', 'RECEIVED', 'APPLYING', 'DEFERRED')",
        )
        .bind(deployment_id)
        .fetch_one(&self.pool)
        .await
        .map_err(map_sqlx_err)?;

        dep.applied_count = applied as u64;
        dep.failed_count = failed as u64;
        dep.pending_count = pending as u64;
        dep.status = if pending == 0 && failed == 0 && applied > 0 {
            AggregateDeploymentStatus::Completed
        } else if pending == 0 && applied > 0 && failed > 0 {
            AggregateDeploymentStatus::PartiallyCompleted
        } else if pending == 0 && failed > 0 && applied == 0 {
            AggregateDeploymentStatus::Failed
        } else {
            AggregateDeploymentStatus::InProgress
        };
        dep.updated_at = Utc::now();
        self.update_deployment(dep.clone()).await?;
        Ok(Some(dep))
    }

    async fn mark_previous_targets_superseded(
        &self,
        device_id: &str,
        current_deployment_id: &str,
    ) -> Result<(), AppError> {
        sqlx::query(
            "UPDATE deployment_targets SET status = 'SUPERSEDED', updated_at = ?
             WHERE device_id = ? AND deployment_id != ? AND status IN ('PENDING', 'DISPATCHED', 'RECEIVED', 'DEFERRED')",
        )
        .bind(Utc::now())
        .bind(device_id)
        .bind(current_deployment_id)
        .execute(&self.pool)
        .await
        .map_err(map_sqlx_err)?;
        Ok(())
    }

    async fn count_targets_by_status(&self, status: PerDeviceStatus) -> Result<u64, AppError> {
        let c: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM deployment_targets WHERE status = ?")
            .bind(enum_to_str(&status))
            .fetch_one(&self.pool)
            .await
            .map_err(map_sqlx_err)?;
        Ok(c as u64)
    }
}

#[async_trait]
impl AuditRepository for MySqlDatabase {
    async fn record_audit(&self, log: AuditLog) -> Result<(), AppError> {
        sqlx::query(
            "INSERT INTO audit_logs (id, actor_id, actor_email, actor_role, action, resource_type, resource_id, details, request_id, simulated, created_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(&log.id)
        .bind(&log.actor_id)
        .bind(&log.actor_email)
        .bind(&log.actor_role)
        .bind(&log.action)
        .bind(&log.resource_type)
        .bind(&log.resource_id)
        .bind(&log.details)
        .bind(&log.request_id)
        .bind(log.simulated)
        .bind(log.created_at)
        .execute(&self.pool)
        .await
        .map_err(map_sqlx_err)?;
        Ok(())
    }

    async fn list_audit_logs(
        &self,
        query: &PaginationQuery,
        resource_type: Option<String>,
        actor_email: Option<String>,
    ) -> Result<PaginatedResponse<AuditLog>, AppError> {
        let page = query.page();
        let page_size = query.page_size();
        let offset = ((page - 1) * page_size) as i64;
        let search = format!("%{}%", query.search.as_deref().unwrap_or(""));
        let rt = resource_type.unwrap_or_default();
        let ae = format!("%{}%", actor_email.unwrap_or_default());

        let total: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM audit_logs
             WHERE (action LIKE ? OR resource_id LIKE ? OR actor_email LIKE ?)
               AND (? = '' OR resource_type = ?)
               AND actor_email LIKE ?",
        )
        .bind(&search)
        .bind(&search)
        .bind(&search)
        .bind(&rt)
        .bind(&rt)
        .bind(&ae)
        .fetch_one(&self.pool)
        .await
        .map_err(map_sqlx_err)?;

        let rows = sqlx::query(
            "SELECT * FROM audit_logs
             WHERE (action LIKE ? OR resource_id LIKE ? OR actor_email LIKE ?)
               AND (? = '' OR resource_type = ?)
               AND actor_email LIKE ?
             ORDER BY created_at DESC LIMIT ? OFFSET ?",
        )
        .bind(&search)
        .bind(&search)
        .bind(&search)
        .bind(&rt)
        .bind(&rt)
        .bind(&ae)
        .bind(page_size as i64)
        .bind(offset)
        .fetch_all(&self.pool)
        .await
        .map_err(map_sqlx_err)?;

        let items = rows
            .into_iter()
            .map(|r| AuditLog {
                id: r.get("id"),
                actor_id: r.get("actor_id"),
                actor_email: r.get("actor_email"),
                actor_role: r.get("actor_role"),
                action: r.get("action"),
                resource_type: r.get("resource_type"),
                resource_id: r.get("resource_id"),
                details: r.get("details"),
                request_id: r.get("request_id"),
                simulated: r.get("simulated"),
                created_at: r.get("created_at"),
            })
            .collect();

        Ok(PaginatedResponse::new(items, total as u64, page, page_size))
    }
}

#[async_trait]
impl OperationsRepository for MySqlDatabase {
    async fn list_app_versions(
        &self,
        query: &PaginationQuery,
    ) -> Result<PaginatedResponse<ApplicationVersion>, AppError> {
        let page = query.page();
        let page_size = query.page_size();
        let offset = ((page - 1) * page_size) as i64;
        let total: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM application_versions")
            .fetch_one(&self.pool)
            .await
            .map_err(map_sqlx_err)?;
        let rows = sqlx::query(
            "SELECT * FROM application_versions ORDER BY version_code DESC LIMIT ? OFFSET ?",
        )
        .bind(page_size as i64)
        .bind(offset)
        .fetch_all(&self.pool)
        .await
        .map_err(map_sqlx_err)?;
        let items = rows
            .into_iter()
            .map(|r| ApplicationVersion {
                id: r.get("id"),
                app_name: r.get("app_name"),
                version_name: r.get("version_name"),
                version_code: r.get("version_code"),
                download_url: r.get("download_url"),
                apk_checksum: r.get("apk_checksum"),
                release_notes: r.get("release_notes"),
                target_android_version: r.get("target_android_version"),
                release_channel: r.get("release_channel"),
                deployment_status: r.get("deployment_status"),
                created_by: r.get("created_by"),
                created_at: r.get("created_at"),
            })
            .collect();
        Ok(PaginatedResponse::new(items, total as u64, page, page_size))
    }

    async fn create_app_version(
        &self,
        version: ApplicationVersion,
    ) -> Result<ApplicationVersion, AppError> {
        sqlx::query(
            "INSERT INTO application_versions
             (id, app_name, version_name, version_code, download_url, apk_checksum, release_notes, target_android_version, release_channel, deployment_status, created_by, created_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(&version.id)
        .bind(&version.app_name)
        .bind(&version.version_name)
        .bind(version.version_code)
        .bind(&version.download_url)
        .bind(&version.apk_checksum)
        .bind(&version.release_notes)
        .bind(&version.target_android_version)
        .bind(&version.release_channel)
        .bind(&version.deployment_status)
        .bind(&version.created_by)
        .bind(version.created_at)
        .execute(&self.pool)
        .await
        .map_err(map_sqlx_err)?;
        Ok(version)
    }

    async fn list_commands(
        &self,
        query: &PaginationQuery,
        device_id: Option<String>,
    ) -> Result<PaginatedResponse<RemoteCommand>, AppError> {
        let page = query.page();
        let page_size = query.page_size();
        let offset = ((page - 1) * page_size) as i64;
        let did = device_id.unwrap_or_default();
        let total: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM command_requests WHERE (? = '' OR target_device_id = ?)",
        )
        .bind(&did)
        .bind(&did)
        .fetch_one(&self.pool)
        .await
        .map_err(map_sqlx_err)?;
        let rows = sqlx::query(
            "SELECT c.*, (SELECT r.result_message FROM command_results r WHERE r.command_id = c.id ORDER BY r.created_at DESC LIMIT 1) as result_message
             FROM command_requests c WHERE (? = '' OR c.target_device_id = ?)
             ORDER BY c.created_at DESC LIMIT ? OFFSET ?",
        )
        .bind(&did)
        .bind(&did)
        .bind(page_size as i64)
        .bind(offset)
        .fetch_all(&self.pool)
        .await
        .map_err(map_sqlx_err)?;

        let items = rows
            .into_iter()
            .map(|r| RemoteCommand {
                id: r.get("id"),
                command_type: str_to_enum(
                    r.get::<String, _>("command_type").as_str(),
                    CommandType::RefreshConfiguration,
                ),
                target_device_id: r.get("target_device_id"),
                payload: r.get("payload"),
                requested_by: r.get("requested_by"),
                status: str_to_enum(
                    r.get::<String, _>("status").as_str(),
                    CommandStatus::Pending,
                ),
                result_message: r.get("result_message"),
                simulated: r.get("simulated"),
                expires_at: r.get("expires_at"),
                created_at: r.get("created_at"),
                updated_at: r.get("updated_at"),
            })
            .collect();
        Ok(PaginatedResponse::new(items, total as u64, page, page_size))
    }

    async fn create_command(&self, cmd: RemoteCommand) -> Result<RemoteCommand, AppError> {
        sqlx::query(
            "INSERT INTO command_requests (id, command_type, target_device_id, payload, requested_by, status, simulated, expires_at, created_at, updated_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(&cmd.id)
        .bind(enum_to_str(&cmd.command_type))
        .bind(&cmd.target_device_id)
        .bind(&cmd.payload)
        .bind(&cmd.requested_by)
        .bind(enum_to_str(&cmd.status))
        .bind(cmd.simulated)
        .bind(cmd.expires_at)
        .bind(cmd.created_at)
        .bind(cmd.updated_at)
        .execute(&self.pool)
        .await
        .map_err(map_sqlx_err)?;
        Ok(cmd)
    }

    async fn update_command_status(
        &self,
        id: &str,
        status: CommandStatus,
        result_message: Option<String>,
    ) -> Result<Option<RemoteCommand>, AppError> {
        let now = Utc::now();
        sqlx::query("UPDATE command_requests SET status = ?, updated_at = ? WHERE id = ?")
            .bind(enum_to_str(&status))
            .bind(now)
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(map_sqlx_err)?;

        let row = sqlx::query("SELECT * FROM command_requests WHERE id = ?")
            .bind(id)
            .fetch_optional(&self.pool)
            .await
            .map_err(map_sqlx_err)?;
        let Some(r) = row else {
            return Ok(None);
        };
        let dev_id: String = r.get("target_device_id");
        sqlx::query(
            "INSERT INTO command_results (id, command_id, device_id, status, result_message, created_at)
             VALUES (?, ?, ?, ?, ?, ?)",
        )
        .bind(Uuid::new_v4().to_string())
        .bind(id)
        .bind(&dev_id)
        .bind(enum_to_str(&status))
        .bind(&result_message)
        .bind(now)
        .execute(&self.pool)
        .await
        .map_err(map_sqlx_err)?;

        Ok(Some(RemoteCommand {
            id: r.get("id"),
            command_type: str_to_enum(
                r.get::<String, _>("command_type").as_str(),
                CommandType::RefreshConfiguration,
            ),
            target_device_id: dev_id,
            payload: r.get("payload"),
            requested_by: r.get("requested_by"),
            status,
            result_message,
            simulated: r.get("simulated"),
            expires_at: r.get("expires_at"),
            created_at: r.get("created_at"),
            updated_at: now,
        }))
    }

    async fn list_settings(&self) -> Result<Vec<SystemSetting>, AppError> {
        let rows = sqlx::query("SELECT * FROM system_settings ORDER BY setting_key ASC")
            .fetch_all(&self.pool)
            .await
            .map_err(map_sqlx_err)?;
        Ok(rows
            .into_iter()
            .map(|r| SystemSetting {
                key: r.get("setting_key"),
                value: r.get("setting_value"),
                description: r.get("description"),
                updated_by: r.get("updated_by"),
                updated_at: r.get("updated_at"),
            })
            .collect())
    }

    async fn upsert_setting(&self, setting: SystemSetting) -> Result<SystemSetting, AppError> {
        sqlx::query(
            "INSERT INTO system_settings (setting_key, setting_value, description, updated_by, updated_at)
             VALUES (?, ?, ?, ?, ?)
             ON DUPLICATE KEY UPDATE setting_value = VALUES(setting_value), description = VALUES(description),
             updated_by = VALUES(updated_by), updated_at = VALUES(updated_at)",
        )
        .bind(&setting.key)
        .bind(&setting.value)
        .bind(&setting.description)
        .bind(&setting.updated_by)
        .bind(setting.updated_at)
        .execute(&self.pool)
        .await
        .map_err(map_sqlx_err)?;
        Ok(setting)
    }

    async fn get_simulator_settings(&self) -> Result<SimulatorSettings, AppError> {
        let row = sqlx::query(
            "SELECT setting_value FROM system_settings WHERE setting_key = 'simulator.settings'",
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(map_sqlx_err)?;
        if let Some(r) = row {
            let val: serde_json::Value = r.get("setting_value");
            if let Ok(parsed) = serde_json::from_value(val) {
                return Ok(parsed);
            }
        }
        Ok(SimulatorSettings {
            response_delay_ms: 250,
            failure_rate: 0.0,
            auto_ack_enabled: true,
        })
    }

    async fn update_simulator_settings(
        &self,
        settings: SimulatorSettings,
    ) -> Result<SimulatorSettings, AppError> {
        let val = serde_json::to_value(&settings).unwrap_or(serde_json::json!({}));
        self.upsert_setting(SystemSetting {
            key: "simulator.settings".to_string(),
            value: val,
            description: "Virtual device simulator timing & failure injection".to_string(),
            updated_by: "system".to_string(),
            updated_at: Utc::now(),
        })
        .await?;
        Ok(settings)
    }

    async fn get_overview_metrics(&self) -> Result<OverviewMetrics, AppError> {
        let total_devices: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM devices")
            .fetch_one(&self.pool)
            .await
            .map_err(map_sqlx_err)?;
        let online_devices: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM devices WHERE connection_status = 'ONLINE'")
                .fetch_one(&self.pool)
                .await
                .map_err(map_sqlx_err)?;
        let offline_devices: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM devices WHERE connection_status = 'OFFLINE'")
                .fetch_one(&self.pool)
                .await
                .map_err(map_sqlx_err)?;
        let unknown_devices: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM devices WHERE connection_status = 'UNKNOWN'")
                .fetch_one(&self.pool)
                .await
                .map_err(map_sqlx_err)?;
        let total_device_groups: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM device_groups")
            .fetch_one(&self.pool)
            .await
            .map_err(map_sqlx_err)?;
        let active_profiles: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM config_profiles WHERE status = 'PUBLISHED'")
                .fetch_one(&self.pool)
                .await
                .map_err(map_sqlx_err)?;
        let pending_deployments: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM devices WHERE sync_status IN ('PENDING', 'APPLYING')",
        )
        .fetch_one(&self.pool)
        .await
        .map_err(map_sqlx_err)?;
        let applied_configurations: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM devices WHERE sync_status = 'IN_SYNC'")
                .fetch_one(&self.pool)
                .await
                .map_err(map_sqlx_err)?;
        let failed_configurations: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM devices WHERE sync_status = 'FAILED'")
                .fetch_one(&self.pool)
                .await
                .map_err(map_sqlx_err)?;
        let configuration_drift: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM devices WHERE desired_version != reported_version",
        )
        .fetch_one(&self.pool)
        .await
        .map_err(map_sqlx_err)?;

        let ver_rows =
            sqlx::query("SELECT app_version, COUNT(*) as cnt FROM devices GROUP BY app_version")
                .fetch_all(&self.pool)
                .await
                .map_err(map_sqlx_err)?;
        let app_version_distribution = ver_rows
            .into_iter()
            .map(|r| DistributionPoint {
                name: r.get("app_version"),
                count: r.get::<i64, _>("cnt") as u64,
            })
            .collect();

        let grp_rows = sqlx::query(
            "SELECT g.name, COUNT(m.device_id) as cnt FROM device_groups g LEFT JOIN device_group_members m ON g.id = m.group_id GROUP BY g.id, g.name",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(map_sqlx_err)?;
        let group_distribution = grp_rows
            .into_iter()
            .map(|r| DistributionPoint {
                name: r.get("name"),
                count: r.get::<i64, _>("cnt") as u64,
            })
            .collect();

        Ok(OverviewMetrics {
            total_devices: total_devices as u64,
            online_devices: online_devices as u64,
            offline_devices: offline_devices as u64,
            unknown_devices: unknown_devices as u64,
            total_device_groups: total_device_groups as u64,
            active_profiles: active_profiles as u64,
            pending_deployments: pending_deployments as u64,
            applied_configurations: applied_configurations as u64,
            failed_configurations: failed_configurations as u64,
            configuration_drift: configuration_drift as u64,
            connectivity_trend: vec![TrendPoint {
                label: "Now".to_string(),
                online: online_devices as u64,
                offline: offline_devices as u64,
            }],
            deployment_trend: vec![DeploymentTrendPoint {
                label: "Current".to_string(),
                applied: applied_configurations as u64,
                failed: failed_configurations as u64,
                pending: pending_deployments as u64,
            }],
            app_version_distribution,
            group_distribution,
        })
    }
}
