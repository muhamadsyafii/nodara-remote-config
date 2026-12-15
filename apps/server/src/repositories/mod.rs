pub mod in_memory;
pub mod mysql;

use async_trait::async_trait;
use std::sync::Arc;

use crate::domain::{
    assignment::ConfigAssignment,
    auth::{AuthSession, User},
    config::{ConfigDefinition, ConfigProfile, ConfigRevision},
    deployment::{Deployment, DeploymentEvent, DeploymentTarget, OutboxEvent, PerDeviceStatus},
    device::{
        ConnectionStatus, Device, DeviceActivityEntry, DeviceConfigDesired, DeviceConfigReported,
        DeviceGroup, SyncStatus,
    },
    operations::{
        ApplicationVersion, AuditLog, CommandStatus, OverviewMetrics, RemoteCommand,
        SimulatorSettings, SystemSetting,
    },
};
use crate::shared::{AppError, PaginatedResponse, PaginationQuery};

#[async_trait]
pub trait UserRepository: Send + Sync {
    async fn find_user_by_email(&self, email: &str) -> Result<Option<User>, AppError>;
    async fn find_user_by_id(&self, id: &str) -> Result<Option<User>, AppError>;
    async fn list_users(
        &self,
        query: &PaginationQuery,
    ) -> Result<PaginatedResponse<User>, AppError>;
    async fn create_user(&self, user: User) -> Result<User, AppError>;
    async fn update_user(&self, user: User) -> Result<User, AppError>;
    async fn create_session(&self, session: AuthSession) -> Result<(), AppError>;
    async fn get_session(&self, token: &str) -> Result<Option<AuthSession>, AppError>;
    async fn delete_session(&self, token: &str) -> Result<(), AppError>;
}

#[async_trait]
pub trait ConfigurationRepository: Send + Sync {
    async fn list_definitions(
        &self,
        query: &PaginationQuery,
        category: Option<String>,
        active_only: Option<bool>,
    ) -> Result<PaginatedResponse<ConfigDefinition>, AppError>;
    async fn get_definition_by_id(&self, id: &str) -> Result<Option<ConfigDefinition>, AppError>;
    async fn get_definition_by_key(&self, key: &str) -> Result<Option<ConfigDefinition>, AppError>;
    async fn create_definition(&self, def: ConfigDefinition) -> Result<ConfigDefinition, AppError>;
    async fn update_definition(&self, def: ConfigDefinition) -> Result<ConfigDefinition, AppError>;
    async fn delete_definition(&self, id: &str) -> Result<(), AppError>;
    async fn all_active_definitions(&self) -> Result<Vec<ConfigDefinition>, AppError>;
}

#[async_trait]
pub trait ProfileRepository: Send + Sync {
    async fn list_profiles(
        &self,
        query: &PaginationQuery,
    ) -> Result<PaginatedResponse<ConfigProfile>, AppError>;
    async fn get_profile(&self, id: &str) -> Result<Option<ConfigProfile>, AppError>;
    async fn create_profile(&self, profile: ConfigProfile) -> Result<ConfigProfile, AppError>;
    async fn update_profile(&self, profile: ConfigProfile) -> Result<ConfigProfile, AppError>;
    async fn list_revisions(
        &self,
        query: &PaginationQuery,
        profile_id: Option<String>,
    ) -> Result<PaginatedResponse<ConfigRevision>, AppError>;
    async fn get_revision(&self, id: &str) -> Result<Option<ConfigRevision>, AppError>;
    async fn next_revision_number(&self) -> Result<i64, AppError>;
    async fn create_revision(&self, revision: ConfigRevision) -> Result<ConfigRevision, AppError>;
}

#[async_trait]
pub trait DeviceRepository: Send + Sync {
    async fn active_device_token_hash(&self, device_id: &str) -> Result<Option<String>, AppError>;
    async fn list_devices(
        &self,
        query: &PaginationQuery,
        status: Option<ConnectionStatus>,
        sync_status: Option<SyncStatus>,
        group_id: Option<String>,
        simulated_only: Option<bool>,
    ) -> Result<PaginatedResponse<Device>, AppError>;
    async fn all_devices(&self) -> Result<Vec<Device>, AppError>;
    async fn get_device(&self, id_or_device_id: &str) -> Result<Option<Device>, AppError>;
    async fn create_device(&self, device: Device) -> Result<Device, AppError>;
    async fn create_devices_batch(&self, devices: Vec<Device>) -> Result<Vec<Device>, AppError>;
    async fn update_device(&self, device: Device) -> Result<Device, AppError>;
    async fn delete_device(&self, id_or_device_id: &str) -> Result<(), AppError>;
    async fn get_desired_config(
        &self,
        device_id: &str,
    ) -> Result<Option<DeviceConfigDesired>, AppError>;
    async fn upsert_desired_config(&self, desired: DeviceConfigDesired) -> Result<(), AppError>;
    async fn get_reported_config(
        &self,
        device_id: &str,
    ) -> Result<Option<DeviceConfigReported>, AppError>;
    async fn upsert_reported_config(&self, reported: DeviceConfigReported) -> Result<(), AppError>;
    async fn add_device_activity(&self, entry: DeviceActivityEntry) -> Result<(), AppError>;
    async fn list_device_activities(
        &self,
        device_id: &str,
        limit: usize,
    ) -> Result<Vec<DeviceActivityEntry>, AppError>;

    // Device Groups
    async fn list_groups(
        &self,
        query: &PaginationQuery,
    ) -> Result<PaginatedResponse<DeviceGroup>, AppError>;
    async fn all_groups(&self) -> Result<Vec<DeviceGroup>, AppError>;
    async fn get_group(&self, id: &str) -> Result<Option<DeviceGroup>, AppError>;
    async fn create_group(&self, group: DeviceGroup) -> Result<DeviceGroup, AppError>;
    async fn update_group(&self, group: DeviceGroup) -> Result<DeviceGroup, AppError>;
    async fn delete_group(&self, id: &str) -> Result<(), AppError>;
}

#[async_trait]
pub trait AssignmentRepository: Send + Sync {
    async fn list_assignments(
        &self,
        query: &PaginationQuery,
    ) -> Result<PaginatedResponse<ConfigAssignment>, AppError>;
    async fn all_active_assignments(&self) -> Result<Vec<ConfigAssignment>, AppError>;
    async fn get_assignment(&self, id: &str) -> Result<Option<ConfigAssignment>, AppError>;
    async fn create_assignment(
        &self,
        assignment: ConfigAssignment,
    ) -> Result<ConfigAssignment, AppError>;
    async fn update_assignment(
        &self,
        assignment: ConfigAssignment,
    ) -> Result<ConfigAssignment, AppError>;
    async fn delete_assignment(&self, id: &str) -> Result<(), AppError>;
}

#[async_trait]
pub trait DeploymentRepository: Send + Sync {
    async fn list_deployments(
        &self,
        query: &PaginationQuery,
    ) -> Result<PaginatedResponse<Deployment>, AppError>;
    async fn get_deployment(&self, id: &str) -> Result<Option<Deployment>, AppError>;
    async fn find_by_idempotency_key(&self, key: &str) -> Result<Option<Deployment>, AppError>;
    async fn create_deployment(
        &self,
        deployment: Deployment,
        targets: Vec<DeploymentTarget>,
        outbox: Vec<OutboxEvent>,
    ) -> Result<Deployment, AppError>;
    async fn update_deployment(&self, deployment: Deployment) -> Result<(), AppError>;
    async fn list_deployment_targets(
        &self,
        deployment_id: &str,
        query: &PaginationQuery,
    ) -> Result<PaginatedResponse<DeploymentTarget>, AppError>;
    async fn list_targets_for_device(
        &self,
        device_id: &str,
    ) -> Result<Vec<DeploymentTarget>, AppError>;
    async fn get_target_by_correlation(
        &self,
        correlation_id: &str,
    ) -> Result<Option<DeploymentTarget>, AppError>;
    async fn update_deployment_target(&self, target: DeploymentTarget) -> Result<(), AppError>;
    async fn add_deployment_event(&self, event: DeploymentEvent) -> Result<(), AppError>;
    async fn list_deployment_events(
        &self,
        deployment_id: &str,
    ) -> Result<Vec<DeploymentEvent>, AppError>;
    async fn list_pending_outbox(&self, limit: usize) -> Result<Vec<OutboxEvent>, AppError>;
    async fn update_outbox_event(&self, event: OutboxEvent) -> Result<(), AppError>;
    async fn recalculate_deployment_counts(
        &self,
        deployment_id: &str,
    ) -> Result<Option<Deployment>, AppError>;
    async fn mark_previous_targets_superseded(
        &self,
        device_id: &str,
        current_deployment_id: &str,
    ) -> Result<(), AppError>;
    async fn count_targets_by_status(&self, status: PerDeviceStatus) -> Result<u64, AppError>;
}

#[async_trait]
pub trait AuditRepository: Send + Sync {
    async fn record_audit(&self, log: AuditLog) -> Result<(), AppError>;
    async fn list_audit_logs(
        &self,
        query: &PaginationQuery,
        resource_type: Option<String>,
        actor_email: Option<String>,
    ) -> Result<PaginatedResponse<AuditLog>, AppError>;
}

#[async_trait]
pub trait OperationsRepository: Send + Sync {
    async fn list_app_versions(
        &self,
        query: &PaginationQuery,
    ) -> Result<PaginatedResponse<ApplicationVersion>, AppError>;
    async fn create_app_version(
        &self,
        version: ApplicationVersion,
    ) -> Result<ApplicationVersion, AppError>;
    async fn list_commands(
        &self,
        query: &PaginationQuery,
        device_id: Option<String>,
    ) -> Result<PaginatedResponse<RemoteCommand>, AppError>;
    async fn create_command(&self, cmd: RemoteCommand) -> Result<RemoteCommand, AppError>;
    async fn update_command_status(
        &self,
        id: &str,
        status: CommandStatus,
        result_message: Option<String>,
    ) -> Result<Option<RemoteCommand>, AppError>;
    async fn list_settings(&self) -> Result<Vec<SystemSetting>, AppError>;
    async fn upsert_setting(&self, setting: SystemSetting) -> Result<SystemSetting, AppError>;
    async fn get_simulator_settings(&self) -> Result<SimulatorSettings, AppError>;
    async fn update_simulator_settings(
        &self,
        settings: SimulatorSettings,
    ) -> Result<SimulatorSettings, AppError>;
    async fn get_overview_metrics(&self) -> Result<OverviewMetrics, AppError>;
}

#[derive(Clone)]
pub struct Repositories {
    pub users: Arc<dyn UserRepository>,
    pub configs: Arc<dyn ConfigurationRepository>,
    pub profiles: Arc<dyn ProfileRepository>,
    pub devices: Arc<dyn DeviceRepository>,
    pub assignments: Arc<dyn AssignmentRepository>,
    pub deployments: Arc<dyn DeploymentRepository>,
    pub audits: Arc<dyn AuditRepository>,
    pub ops: Arc<dyn OperationsRepository>,
}
