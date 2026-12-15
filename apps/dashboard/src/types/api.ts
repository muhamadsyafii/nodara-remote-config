export type RoleName = 'SUPER_ADMIN' | 'ADMIN' | 'OPERATOR' | 'VIEWER';

export interface UserPublic {
  id: string;
  email: string;
  display_name: string;
  role: RoleName;
  permissions: string[];
  is_active: boolean;
  created_at: string;
  updated_at: string;
}

export interface PaginatedResponse<T> {
  items: T[];
  total: number;
  page: number;
  page_size: number;
  total_pages: number;
}

export interface ApiResponse<T> {
  success: boolean;
  data: T;
  request_id?: string;
  timestamp: string;
}

export type ConfigDataType =
  | 'BOOLEAN'
  | 'INTEGER'
  | 'DECIMAL'
  | 'STRING'
  | 'JSON_OBJECT'
  | 'JSON_ARRAY'
  | 'URL'
  | 'ENUM';

export type RiskLevel = 'LOW' | 'MEDIUM' | 'HIGH' | 'CRITICAL';

export interface ConfigDefinition {
  id: string;
  key: string;
  display_name: string;
  description: string;
  category: string;
  data_type: ConfigDataType;
  default_value: unknown;
  validation_rules: Record<string, unknown>;
  is_required: boolean;
  is_sensitive: boolean;
  requires_restart: boolean;
  risk_level: RiskLevel;
  min_app_version_code?: number | null;
  is_active: boolean;
  version: number;
  created_by: string;
  updated_by: string;
  created_at: string;
  updated_at: string;
}

export type ProfileStatus = 'DRAFT' | 'PUBLISHED' | 'ARCHIVED';

export interface ConfigProfile {
  id: string;
  name: string;
  description: string;
  status: ProfileStatus;
  current_revision: number;
  values: Record<string, unknown>;
  created_by: string;
  updated_by: string;
  created_at: string;
  updated_at: string;
}

export type DiffKind = 'ADDED' | 'MODIFIED' | 'REMOVED' | 'UNCHANGED';

export interface DiffEntry {
  key: string;
  kind: DiffKind;
  old_value?: unknown;
  new_value?: unknown;
}

export interface ConfigRevision {
  id: string;
  profile_id?: string | null;
  version_number: number;
  snapshot: Record<string, unknown>;
  previous_revision_id?: string | null;
  changed_parameters: DiffEntry[];
  created_by: string;
  change_reason: string;
  deployment_target_summary?: string | null;
  checksum: string;
  created_at: string;
}

export type ConnectionStatus = 'ONLINE' | 'OFFLINE' | 'UNKNOWN';
export type SyncStatus = 'IN_SYNC' | 'OUT_OF_SYNC' | 'PENDING' | 'APPLYING' | 'FAILED' | 'UNKNOWN';

export interface Device {
  id: string;
  device_id: string;
  name: string;
  model: string;
  manufacturer: string;
  android_version: string;
  app_version: string;
  app_version_code: number;
  location: string;
  ip_address?: string | null;
  tags: string[];
  group_ids: string[];
  connection_status: ConnectionStatus;
  sync_status: SyncStatus;
  desired_version: number;
  reported_version: number;
  last_seen_at?: string | null;
  last_config_sync_at?: string | null;
  is_active: boolean;
  is_simulated: boolean;
  registered_at: string;
  updated_at: string;
}

export type GroupType =
  | 'CUSTOMER'
  | 'COMPANY'
  | 'LOCATION'
  | 'REGION'
  | 'DEVICE_MODEL'
  | 'APPLICATION_VERSION'
  | 'ENVIRONMENT'
  | 'CUSTOM';

export interface DeviceGroup {
  id: string;
  name: string;
  description: string;
  group_type: GroupType;
  member_device_ids: string[];
  created_by: string;
  created_at: string;
  updated_at: string;
}

export type AssignmentTargetType = 'SINGLE_DEVICE' | 'MULTIPLE_DEVICES' | 'DEVICE_GROUP' | 'ALL_DEVICES';

export interface ConfigAssignment {
  id: string;
  name: string;
  description: string;
  target_type: AssignmentTargetType;
  target_ids: string[];
  profile_id?: string | null;
  config_values: Record<string, unknown>;
  priority: number;
  is_active: boolean;
  created_by: string;
  created_at: string;
  updated_at: string;
}

export interface ConflictItem {
  device_id: string;
  key: string;
  priority: number;
  conflicting_assignments: {
    assignment_id: string;
    assignment_name: string;
    value: unknown;
  }[];
}

export interface AssignmentPreview {
  target_type: AssignmentTargetType;
  target_ids: string[];
  affected_device_count: number;
  affected_device_ids: string[];
  online_device_count: number;
  offline_device_count: number;
  changes_sample: DiffEntry[];
  conflicts: ConflictItem[];
  unsupported_app_version_devices: string[];
  risk_level: RiskLevel;
  can_deploy: boolean;
}

export interface Deployment {
  id: string;
  idempotency_key: string;
  revision_id: string;
  version_number: number;
  target_type: AssignmentTargetType;
  target_ids: string[];
  target_snapshot_device_ids: string[];
  status: string;
  change_reason: string;
  total_targets: number;
  applied_count: number;
  failed_count: number;
  pending_count: number;
  created_by: string;
  created_at: string;
  updated_at: string;
}

export interface DeploymentTarget {
  id: string;
  deployment_id: string;
  device_id: string;
  status: string;
  correlation_id: string;
  attempts: number;
  last_error?: string | null;
  dispatched_at?: string | null;
  acked_at?: string | null;
  updated_at: string;
}

export interface DeploymentEvent {
  id: string;
  deployment_id: string;
  device_id: string;
  status: string;
  correlation_id: string;
  message: string;
  simulated: boolean;
  created_at: string;
}

export interface OverviewMetrics {
  total_devices: number;
  online_devices: number;
  offline_devices: number;
  unknown_devices: number;
  total_device_groups: number;
  active_profiles: number;
  pending_deployments: number;
  applied_configurations: number;
  failed_configurations: number;
  configuration_drift: number;
  connectivity_trend: { label: string; online: number; offline: number }[];
  deployment_trend: { label: string; applied: number; failed: number; pending: number }[];
  app_version_distribution: { name: string; count: number }[];
  group_distribution: { name: string; count: number }[];
}

export interface SystemHealth {
  status: string;
  app_name: string;
  app_env: string;
  app_mode: string;
  database_status: string;
  mqtt_status: string;
  mqtt_enabled: boolean;
  mqtt_host?: string | null;
  mqtt_port: number;
  mock_auth_enabled: boolean;
  timestamp: string;
}

export interface ApplicationVersion {
  id: string;
  app_name: string;
  version_name: string;
  version_code: number;
  download_url: string;
  apk_checksum: string;
  release_notes: string;
  target_android_version: string;
  release_channel: string;
  deployment_status: string;
  created_by: string;
  created_at: string;
}

export interface RemoteCommand {
  id: string;
  command_type: string;
  target_device_id: string;
  payload: Record<string, unknown>;
  requested_by: string;
  status: string;
  result_message?: string | null;
  simulated: boolean;
  expires_at: string;
  created_at: string;
  updated_at: string;
}

export interface AuditLog {
  id: string;
  actor_id: string;
  actor_email: string;
  actor_role: string;
  action: string;
  resource_type: string;
  resource_id: string;
  details: Record<string, unknown>;
  request_id?: string | null;
  simulated: boolean;
  created_at: string;
}

export interface MqttMessageLog {
  id: string;
  device_id: string;
  topic: string;
  direction: string;
  qos: number;
  retained: boolean;
  correlation_id: string;
  sanitized_payload: Record<string, unknown>;
  ack_status: string;
  simulated: boolean;
  created_at: string;
}

export interface MqttMonitorData {
  monitor_topic: string | null;
  stats: {
    state: string;
    mode: string;
    client_id: string;
    published_count: number;
    received_count: number;
    failed_count: number;
  };
  messages: MqttMessageLog[];
}

export interface SystemSetting {
  key: string;
  value: unknown;
  description: string;
  updated_by: string;
  updated_at: string;
}

export interface DeviceActivityEntry {
  id: string;
  device_id: string;
  event_type: string;
  message: string;
  simulated: boolean;
  created_at: string;
}
