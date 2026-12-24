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

export interface ScheduledTaskEntry {
  id: string
  task_name: string
  task_path: string
  state: string
  enabled: boolean
  runs_at_startup: boolean
  action: string
}

export const CATEGORIES = [
  'system', 'hardware', 'storage', 'drivers', 'network', 'connections', 'security', 'updates',
  'performance', 'power', 'services', 'startup', 'tasks', 'events', 'software'
] as const

export type CategoryId = (typeof CATEGORIES)[number]

/** Objet JSON renvoyé par un collecteur. */
export type Row = Record<string, unknown>

export interface SectionIssue {
  scope: string
  code: 'denied' | 'unsupported' | 'error'
  message: string
}

/** Un champ `null` est indisponible : sa cause figure dans `issues`. */
export interface Section {
  category: CategoryId
  status: 'ok' | 'partial' | 'failed'
  collected_at: string
  duration_ms: number
  data: Row | null
  issues: SectionIssue[]
}

export type FindingState = 'ok' | 'not_applicable' | 'unknown' | 'warning' | 'critical'

export interface Finding {
  id: string
  category: CategoryId
  state: FindingState
  title: string
  detail: string
  params: Record<string, string>
  advice: string | null
  action: string | null
}

export interface Report {
  schema_version: number
  generator: string
  generated_at: string
  language: 'fr' | 'en'
  anonymized: boolean
  elevated: boolean
  host_name: string | null
  summary: Record<FindingState, number>
  findings: Finding[]
  sections: Section[]
}

export interface RepairInfo {
  id: string
  group: 'system' | 'updates' | 'security' | 'network'
  title: string
  description: string
  risk: 'none' | 'low' | 'medium'
  admin: boolean
  cancellable: boolean
  reboot: boolean
  commands: string[]
}

export interface RepairProgress {
  id: string
  step: number
  steps: number
  line: string
  percent: number | null
}

export interface RepairResult {
  id: string
  status: 'success' | 'failed' | 'cancelled' | 'timed_out'
  exit_code: number | null
  verdict: string | null
  reboot: boolean
  output: string
}
