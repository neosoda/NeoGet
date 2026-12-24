import { useCallback, useEffect, useState } from 'react'
import { Activity, HardDrive, History, Package, RefreshCw, Shield, Sparkles } from 'lucide-react'
import { invoke } from '@tauri-apps/api/core'
import type {
  BackupEntry,
  CleanupReceipt,
  OperationRecord,
  SystemDiagnostic,
  VolumeInfo
} from '../types'
import { formatBytes, formatDate } from '../utils/format'
import { showToast } from './ToastContainer'

export type DashboardTarget = 'updates' | 'cleanup' | 'storage' | 'toolkit' | 'diagnostic' | 'history'

export default function DashboardView({
  isAdmin,
  onNavigate
}: {
  isAdmin: boolean
  onNavigate: (target: DashboardTarget) => void
}) {
  const [volumes, setVolumes] = useState<VolumeInfo[]>([])
  const [diag, setDiag] = useState<SystemDiagnostic | null>(null)
  const [receipts, setReceipts] = useState<CleanupReceipt[]>([])
  const [backups, setBackups] = useState<BackupEntry[]>([])
  const [operations, setOperations] = useState<OperationRecord[]>([])
  const [loading, setLoading] = useState(false)

  const load = useCallback(async () => {
    setLoading(true)
    try {
      const [volumeList, diagnostic, receiptList, backupList, operationList] = await Promise.all([
        invoke<VolumeInfo[]>('storage_list_volumes').catch(() => [] as VolumeInfo[]),
        invoke<SystemDiagnostic>('get_system_diagnostic').catch(() => null),
        invoke<CleanupReceipt[]>('cleanup_history').catch(() => [] as CleanupReceipt[]),
        invoke<BackupEntry[]>('backup_list').catch(() => [] as BackupEntry[]),
        invoke<OperationRecord[]>('list_operations').catch(() => [] as OperationRecord[])
      ])
      setVolumes(volumeList)
      setDiag(diagnostic)
      setReceipts(receiptList)
      setBackups(backupList)
      setOperations(operationList)
    } catch (e) {
      console.error(e)
      showToast(`Tableau de bord incomplet : ${e}`, 'error')
    } finally {
      setLoading(false)
    }
  }, [])

  useEffect(() => {
    void load()
  }, [load])

  const lastReceipt = receipts[0]
  const activeOperations = operations.filter(op => op.status === 'running' || op.status === 'queued')
  const pendingBackups = backups.filter(entry => !entry.restored_at)

  return (
    <div className="space-y-5 pb-24">
      <div className="surface-strong p-5">
        <div className="flex flex-col gap-4 lg:flex-row lg:items-end lg:justify-between">
          <div>
            <h2 className="page-title">Tableau de bord</h2>
            <p className="page-copy mt-2">
              État réel du poste : stockage, ressources, opérations en cours et dernière activité de
              nettoyage.
            </p>
          </div>
          <button onClick={load} disabled={loading} className="btn-secondary self-start" type="button">
            <RefreshCw className={`h-4 w-4 ${loading ? 'animate-spin' : ''}`} />
            Actualiser
          </button>
        </div>
      </div>

      <div className="grid gap-3 sm:grid-cols-2 xl:grid-cols-4">
        <StatCard
          icon={<Shield className="h-4 w-4" />}
          label="Session"
          value={isAdmin ? 'Administrateur' : 'Droits standard'}
          detail={diag ? `${diag.os_name}` : 'Diagnostic indisponible'}
        />
        <StatCard
          icon={<Activity className="h-4 w-4" />}
          label="Opérations en cours"
          value={String(activeOperations.length)}
          detail={activeOperations.length > 0 ? activeOperations[0].packageName : 'Aucune file active'}
        />
        <StatCard
          icon={<History className="h-4 w-4" />}
          label="Sauvegardes restaurables"
          value={String(pendingBackups.length)}
          detail={`${backups.length} au total`}
        />
        <StatCard
          icon={<Sparkles className="h-4 w-4" />}
          label="Dernier nettoyage"
          value={lastReceipt ? formatBytes(lastReceipt.total_deleted_bytes) : '—'}
          detail={lastReceipt ? formatDate(lastReceipt.started_at) : 'Aucun nettoyage'}
        />
      </div>

      <div className="grid gap-5 xl:grid-cols-[minmax(0,1fr)_340px]">
        <section className="space-y-5">
          <div className="surface-strong p-5">
            <h3 className="font-heading text-base font-extrabold text-slate-950 dark:text-white">
              Volumes
            </h3>
            {volumes.length === 0 && (
              <p className="mt-3 text-sm font-semibold text-slate-500">Aucun volume détecté.</p>
            )}
            <div className="mt-4 space-y-3">
              {volumes.map(volume => {
                const used = Math.max(0, volume.size - volume.free)
                const percent = volume.size > 0 ? Math.round((used / volume.size) * 100) : 0
                return (
                  <div key={volume.device_id}>
                    <div className="flex items-center justify-between text-xs font-bold">
                      <span className="flex items-center gap-2 text-slate-900 dark:text-white">
                        <HardDrive className="h-3.5 w-3.5 text-accent" />
                        {volume.device_id} {volume.label ? `— ${volume.label}` : ''}
                      </span>
                      <span className="text-slate-500">
                        {formatBytes(volume.free)} libres ({percent}% utilisé)
                      </span>
                    </div>
                    <div className="mt-1.5 h-2 w-full overflow-hidden rounded-full bg-slate-200 dark:bg-white/10">
                      <div
                        className={`h-full rounded-full ${
                          percent > 90 ? 'bg-error' : percent > 75 ? 'bg-warning' : 'bg-accent'
                        }`}
                        style={{ width: `${percent}%` }}
                      />
                    </div>
                  </div>
                )
              })}
            </div>
          </div>

          {diag && (
            <div className="surface-strong p-5">
              <h3 className="font-heading text-base font-extrabold text-slate-950 dark:text-white">
                Ressources
              </h3>
              <div className="mt-4 grid gap-3 sm:grid-cols-2">
                <div className="rounded-lg border border-slate-200/70 p-3 dark:border-white/10">
                  <p className="text-[11px] font-bold uppercase tracking-[0.12em] text-slate-500">
                    Mémoire
                  </p>
                  <p className="mt-1 text-lg font-extrabold text-slate-950 dark:text-white">
                    {diag.ram_free} Go libres
                  </p>
                  <p className="text-xs font-semibold text-slate-500">
                    {diag.ram_used} Go utilisés sur {diag.ram_total} Go
                  </p>
                </div>
                <div className="rounded-lg border border-slate-200/70 p-3 dark:border-white/10">
                  <p className="text-[11px] font-bold uppercase tracking-[0.12em] text-slate-500">
                    WinGet
                  </p>
                  <p className="mt-1 text-lg font-extrabold text-slate-950 dark:text-white">
                    v{diag.winget_version}
                  </p>
                  <p className="text-xs font-semibold text-slate-500">
                    Mode développeur : {diag.dev_mode ? 'activé' : 'désactivé'}
                  </p>
                </div>
              </div>
            </div>
          )}
        </section>

        <aside className="space-y-3">
          <div className="surface-strong p-5">
            <h3 className="font-heading text-base font-extrabold text-slate-950 dark:text-white">
              Accès rapide
            </h3>
            <div className="mt-4 space-y-2">
              {(
                [
                  ['updates', 'Mises à jour WinGet', Package],
                  ['cleanup', 'Nettoyer le poste', Sparkles],
                  ['storage', 'Analyser le stockage', HardDrive],
                  ['toolkit', 'Optimisations Windows', Activity],
                  ['diagnostic', 'System Doctor', Shield],
                  ['history', 'Historique et restaurations', History]
                ] as const
              ).map(([target, label, Icon]) => (
                <button
                  key={target}
                  onClick={() => onNavigate(target)}
                  className="btn-secondary w-full justify-start text-xs"
                  type="button"
                >
                  <Icon className="h-4 w-4" />
                  {label}
                </button>
              ))}
            </div>
          </div>
        </aside>
      </div>
    </div>
  )
}

function StatCard({
  icon,
  label,
  value,
  detail
}: {
  icon: React.ReactNode
  label: string
  value: string
  detail: string
}) {
  return (
    <div className="card">
      <div className="flex items-center gap-2 text-xs font-bold uppercase tracking-[0.12em] text-slate-500">
        {icon}
        {label}
      </div>
      <p className="mt-2 text-2xl font-extrabold text-slate-950 dark:text-white">{value}</p>
      <p className="mt-1 truncate text-xs font-semibold text-slate-500">{detail}</p>
    </div>
  )
}
