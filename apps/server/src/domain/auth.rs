use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum RoleName {
    SuperAdmin,
    Admin,
    Operator,
    Viewer,
}

impl RoleName {
    pub fn as_str(&self) -> &'static str {
        match self {
            RoleName::SuperAdmin => "SUPER_ADMIN",
            RoleName::Admin => "ADMIN",
            RoleName::Operator => "OPERATOR",
            RoleName::Viewer => "VIEWER",
        }
    }

    pub fn permissions(&self) -> Vec<Permission> {
        match self {
            RoleName::SuperAdmin => vec![
                Permission::ViewDevices,
                Permission::ManageDevices,
                Permission::ViewConfiguration,
                Permission::EditConfiguration,
                Permission::PublishConfiguration,
                Permission::RollbackConfiguration,
                Permission::ManageApplicationVersions,
                Permission::ExecuteRemoteCommands,
                Permission::ViewAuditLogs,
                Permission::ManageUsers,
            ],
            RoleName::Admin => vec![
                Permission::ViewDevices,
                Permission::ManageDevices,
                Permission::ViewConfiguration,
                Permission::EditConfiguration,
                Permission::PublishConfiguration,
                Permission::RollbackConfiguration,
                Permission::ManageApplicationVersions,
                Permission::ExecuteRemoteCommands,
                Permission::ViewAuditLogs,
            ],
            RoleName::Operator => vec![
                Permission::ViewDevices,
                Permission::ManageDevices,
                Permission::ViewConfiguration,
                Permission::EditConfiguration,
                Permission::PublishConfiguration,
                Permission::ExecuteRemoteCommands,
            ],
            RoleName::Viewer => vec![
                Permission::ViewDevices,
                Permission::ViewConfiguration,
                Permission::ViewAuditLogs,
            ],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Permission {
    ViewDevices,
    ManageDevices,
    ViewConfiguration,
    EditConfiguration,
    PublishConfiguration,
    RollbackConfiguration,
    ManageApplicationVersions,
    ExecuteRemoteCommands,
    ViewAuditLogs,
    ManageUsers,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct User {
    pub id: String,
    pub email: String,
    pub display_name: String,
    #[serde(skip_serializing)]
    pub password_hash: String,
    pub role: RoleName,
    pub is_active: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct UserPublic {
    pub id: String,
    pub email: String,
    pub display_name: String,
    pub role: RoleName,
    pub permissions: Vec<Permission>,
    pub is_active: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl From<&User> for UserPublic {
    fn from(u: &User) -> Self {
        Self {
            id: u.id.clone(),
            email: u.email.clone(),
            display_name: u.display_name.clone(),
            role: u.role.clone(),
            permissions: u.role.permissions(),
            is_active: u.is_active,
            created_at: u.created_at,
            updated_at: u.updated_at,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct RoleDefinition {
    pub name: RoleName,
    pub description: String,
    pub permissions: Vec<Permission>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuthSession {
    pub token: String,
    pub user_id: String,
    pub email: String,
    pub role: RoleName,
    pub csrf_token: String,
    pub expires_at: DateTime<Utc>,
    pub created_at: DateTime<Utc>,
}
