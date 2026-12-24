export interface CartItem {
  id: string
  name: string
}

export interface OperationRecord {
  id: string
  kind: 'install' | 'upgrade' | 'uninstall'
  packageId: string
  packageName: string
  status: 'queued' | 'running' | 'success' | 'failed' | 'cancelled'
  queuedAt: number
  startedAt: number | null
  finishedAt: number | null
  result: string | null
  error: string | null
}

export interface ProgressPayload {
  current_index: number
  total: number
  current_name: string
  message: string
  progress_percent?: number | null
  is_finished: boolean
  error: string | null
}

export interface Software {
  name: string
  package: string
  description: string
}

export interface Category {
  name: string
  icon: string
  color: string
  software: Software[]
}

export interface WinGetResult {
  name: string
  id: string
  version: string
  source: string
}

export interface UpgradeResult {
  name: string
  id: string
  version: string
  available: string
  source: string
}

export interface InstalledResult {
  name: string
  id: string
  version: string
  available: string
  source: string
}

export interface SystemDiagnostic {
  os_name: string
  os_version: string
  ram_total: number
  ram_used: number
  ram_free: number
  disk_total: number
  disk_used: number
  disk_free: number
  dev_mode: boolean
  winget_version: string
}

export interface WinGetSource {
  name: string
  argument: string
}

export interface WindowsTweak {
  id: string
  name: string
  description: string
  category: string
  risk: string
  enabled: boolean
  requires_admin: boolean
  restart_required: string | null
  reversible: boolean
}

export interface TweakApplyResult {
  id: string
  enabled: boolean
  message: string
  backup_id: string
  reversible: boolean
}

export interface CleanupRuleReport {
  id: string
  name: string
  description: string
  category: string
  risk: 'low' | 'medium' | 'high'
  mode: string
  native_action: string | null
  requires_admin: boolean
  requires_process_closed: string | null
  process_running: boolean
  default_selected: boolean
  available: boolean
  unavailable_reason: string | null
  estimated_bytes: number
  file_count: number
  target_count: number
  targets: string[]
  estimate_measurable: boolean
}

export interface CleanupScanReport {
  catalog_version: string
  generated_at: string
  is_admin: boolean
  exclusions: string[]
  rules: CleanupRuleReport[]
  total_estimated_bytes: number
  truncated: boolean
}

export interface CleanupRuleResult {
  id: string
  name: string
  status: string
  reason: string | null
  estimated_bytes: number
  deleted_bytes: number
  deleted_files: number
  skipped_files: number
  error_count: number
  errors: string[]
  estimate_measurable: boolean
}

export interface CleanupReceipt {
  id: string
  started_at: string
  finished_at: string
  duration_secs: number
  cancelled: boolean
  timed_out: boolean
  rules: CleanupRuleResult[]
  total_estimated_bytes: number
  total_deleted_bytes: number
  total_deleted_files: number
  total_skipped_files: number
  total_errors: number
}

export interface CleanupCatalogInfo {
  schema_version: number
  catalog_version: string
  rule_count: number
  categories: string[]
}

export interface VolumeInfo {
  device_id: string
  label: string
  filesystem: string
  size: number
  free: number
  drive_type: number
}

export interface StorageEntry {
  path: string
  name: string
  is_dir: boolean
  size_bytes: number
  file_count: number
}

export interface StorageAnalyzeReport {
  root: string
  total_bytes: number
  total_files: number
  entries: StorageEntry[]
  scanned_entries: number
  truncated: boolean
  duration_ms: number
}

export interface LargeFile {
  path: string
  name: string
  size_bytes: number
}

export interface FileTypeReport {
  extension: string
  size_bytes: number
  file_count: number
}

export interface DuplicateGroup {
  size_bytes: number
  wasted_bytes: number
  hash: string
  partial_hash: boolean
  paths: string[]
}

export interface DeletionResult {
  requested: number
  deleted_files: number
  deleted_bytes: number
  skipped: number
  errors: string[]
}

export interface StorageSnapshot {
  id: string
  root: string
  total_bytes: number
  total_files: number
  taken_at: string
}

export interface BackupEntry {
  id: string
  kind: string
  label: string
  created_at: string
  restored_at: string | null
  restorable: boolean
  notes: string | null
  items: unknown[]
  checksum: string
}

export interface WindowsAppPackage {
  name: string
  package_full_name: string
  publisher: string
  version: string
  install_location: string
  is_framework: boolean
  removable: boolean
}

export interface StartupEntry {
  id: string
  name: string
  command: string
  location: string
  scope: string
  kind: string
  value_name: string
  enabled: boolean
  target_path: string
  target_exists: boolean
  publisher: string
  signature_status: string
  invalid: boolean
}

export interface WindowsService {
  name: string
  display_name: string
  state: string
  start_mode: string
  start_name: string
  path_name: string
  description: string
  critical: boolean
  managed: boolean
}

export interface HealthCheck {
  id: string
  label: string
  severity: 'ok' | 'warning' | 'error'
  detail: string
  recommendation: string
  action: string | null
  action_label: string | null
}

export interface ScheduledTaskEntry {
  id: string
  task_name: string
  task_path: string
  state: string
  enabled: boolean
}
