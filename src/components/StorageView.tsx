import { useCallback, useEffect, useState } from 'react'
import {
  AlertTriangle,
  ChevronRight,
  Copy,
  FileSearch,
  FolderOpen,
  HardDrive,
  History,
  Layers,
  RefreshCw,
  Trash2,
  X
} from 'lucide-react'
import { invoke } from '@tauri-apps/api/core'
import type {
  DeletionResult,
  DuplicateGroup,
  FileTypeReport,
  LargeFile,
  StorageAnalyzeReport,
  StorageEntry,
  StorageSnapshot,
  VolumeInfo
} from '../types'
import { formatBytes, formatDate } from '../utils/format'
import { showToast } from './ToastContainer'
import { errorText, t } from '../i18n'

type StorageTab = 'usage' | 'large' | 'types' | 'duplicates' | 'history'

export default function StorageView() {
  const [volumes, setVolumes] = useState<VolumeInfo[]>([])
  const [path, setPath] = useState('C:\\')
  const [tab, setTab] = useState<StorageTab>('usage')
  const [loading, setLoading] = useState(false)
  const [report, setReport] = useState<StorageAnalyzeReport | null>(null)
  const [largeFiles, setLargeFiles] = useState<LargeFile[]>([])
  const [types, setTypes] = useState<FileTypeReport[]>([])
  const [duplicates, setDuplicates] = useState<DuplicateGroup[]>([])
  const [snapshots, setSnapshots] = useState<StorageSnapshot[]>([])
  const [selectedFiles, setSelectedFiles] = useState<string[]>([])
  const [confirming, setConfirming] = useState(false)
  const [result, setResult] = useState<DeletionResult | null>(null)

  const loadVolumes = useCallback(async () => {
    try {
      setVolumes(await invoke<VolumeInfo[]>('storage_list_volumes'))
    } catch (e) {
      console.error(e)
      showToast(t('Inventaire des volumes impossible : {e}', { e: errorText(e) }), 'error')
    }
  }, [])

  useEffect(() => {
    void loadVolumes()
  }, [loadVolumes])

  const runAnalysis = useCallback(
    async (target: StorageTab, root: string) => {
      setLoading(true)
      setSelectedFiles([])
      setConfirming(false)
      try {
        if (target === 'usage') {
          setReport(await invoke<StorageAnalyzeReport>('storage_analyze', { path: root }))
        } else if (target === 'large') {
          setLargeFiles(
            await invoke<LargeFile[]>('storage_largest_files', {
              path: root,
              minBytes: 50 * 1024 * 1024,
              limit: 100
            })
          )
        } else if (target === 'types') {
          setTypes(await invoke<FileTypeReport[]>('storage_file_types', { path: root }))
        } else if (target === 'history') {
          setSnapshots(await invoke<StorageSnapshot[]>('storage_history', { path: root }))
        } else {
          setDuplicates(
            await invoke<DuplicateGroup[]>('storage_duplicates', {
              path: root,
              minBytes: 1024 * 1024
            })
          )
        }
      } catch (e) {
        console.error(e)
        showToast(t('Analyse impossible : {e}', { e: errorText(e) }), 'error')
      } finally {
        setLoading(false)
      }
    },
    []
  )

  useEffect(() => {
    void runAnalysis(tab, path)
  }, [tab, path, runAnalysis])

  const handleCancel = async () => {
    try {
      await invoke('storage_cancel')
      showToast(t('Annulation demandée.'), 'info')
    } catch (e) {
      console.error(e)
    }
  }

  const toggleFile = (filePath: string) => {
    setConfirming(false)
    setSelectedFiles(prev =>
      prev.includes(filePath) ? prev.filter(item => item !== filePath) : [...prev, filePath]
    )
  }

  const handleDelete = async () => {
    if (selectedFiles.length === 0) return
    if (!confirming) {
      setConfirming(true)
      return
    }
    setConfirming(false)
    setLoading(true)
    try {
      const deletion = await invoke<DeletionResult>('storage_delete_files', { paths: selectedFiles })
      setResult(deletion)
      showToast(
        t('{deleted_files} fichier(s) supprimé(s) ({v1}).', { deleted_files: deletion.deleted_files, v1: formatBytes(deletion.deleted_bytes) }),
        deletion.errors.length > 0 ? 'error' : 'success'
      )
      setSelectedFiles([])
      await runAnalysis(tab, path)
    } catch (e) {
      console.error(e)
      showToast(t('Suppression refusée : {e}', { e: errorText(e) }), 'error')
    } finally {
      setLoading(false)
    }
  }

  const handleTakeSnapshot = async () => {
    setLoading(true)
    try {
      const snapshot = await invoke<StorageSnapshot>('storage_take_snapshot', { path })
      setSnapshots(prev => [...prev, snapshot].sort((a, b) => a.taken_at.localeCompare(b.taken_at)))
      showToast(t('Instantané enregistré : {v0}.', { v0: formatBytes(snapshot.total_bytes) }), 'success')
    } catch (e) {
      console.error(e)
      showToast(t('Instantané impossible : {e}', { e: errorText(e) }), 'error')
    } finally {
      setLoading(false)
    }
  }

  const openInExplorer = async (target: string) => {
    try {
      await invoke('storage_open_in_explorer', { path: target })
    } catch (e) {
      showToast(t('Ouverture impossible : {e}', { e: errorText(e) }), 'error')
    }
  }

  return (
    <div className="space-y-5 pb-24">
      <div>
        <div className="flex flex-col gap-4 lg:flex-row lg:items-end lg:justify-between">
          <div className="min-w-0 flex-1">
            <h1 className="page-title">{t('Analyse du stockage')}</h1>
            <p className="page-copy mt-2">
              {t('Occupation par dossier, gros fichiers, répartition par type et doublons. Les analyses sont en lecture seule, annulables et ne suivent jamais les points de jonction.')}
            </p>
          </div>
          <div className="flex flex-wrap gap-2 lg:shrink-0">
            <button onClick={() => runAnalysis(tab, path)} disabled={loading} className="btn-secondary" type="button">
              <RefreshCw className={`h-4 w-4 ${loading ? 'animate-spin' : ''}`} />
              {t('Actualiser')}
            </button>
            {loading && (
              <button onClick={handleCancel} className="btn-secondary" type="button">
                <X className="h-4 w-4" />
                {t('Annuler')}
              </button>
            )}
          </div>
        </div>

        <div className="mt-4 grid gap-3 lg:grid-cols-[minmax(0,1fr)_auto]">
          <input
            value={path}
            onChange={event => setPath(event.target.value)}
            className="input-field font-mono text-xs"
            placeholder={t('Dossier à analyser (ex. C:\\\\Users)')}
          />
          <button onClick={() => runAnalysis(tab, path)} disabled={loading} className="btn-primary" type="button">
            {t('Analyser ce dossier')}
          </button>
        </div>
      </div>

      {volumes.length > 0 && (
        <div className="grid gap-3 sm:grid-cols-2 xl:grid-cols-4">
          {volumes.map(volume => {
            const used = Math.max(0, volume.size - volume.free)
            const percent = volume.size > 0 ? Math.round((used / volume.size) * 100) : 0
            return (
              <button
                key={volume.device_id}
                onClick={() => setPath(`${volume.device_id}\\`)}
                className="card text-left"
                type="button"
              >
                <div className="flex items-center justify-between">
                  <span className="flex items-center gap-2 text-sm font-extrabold text-slate-950 dark:text-white">
                    <HardDrive className="h-4 w-4 text-accent" />
                    {volume.device_id}
                  </span>
                  <span className="text-xs font-bold text-slate-500">{percent}{t('% utilisé')}</span>
                </div>
                <p className="mt-1 truncate text-xs font-semibold text-slate-500">
                  {volume.label || t('Sans libellé')} — {volume.filesystem}
                </p>
                <div className="mt-3 h-2 w-full overflow-hidden rounded-full bg-slate-200 dark:bg-white/10">
                  <div
                    className={`h-full rounded-full ${percent > 90 ? 'bg-error' : percent > 75 ? 'bg-warning' : 'bg-accent'}`}
                    style={{ width: `${percent}%` }}
                  />
                </div>
                <p className="mt-2 text-xs font-semibold text-slate-500">
                  {formatBytes(volume.free)}{' '}{t('libres sur')}{' '}{formatBytes(volume.size)}
                </p>
              </button>
            )
          })}
        </div>
      )}

      {result && (
        <div className="surface-strong p-4 text-xs">
          <p className="font-bold text-slate-900 dark:text-white">
            {t('Suppression :')}{' '}{result.deleted_files}{' '}{t('fichier(s),')}{' '}{formatBytes(result.deleted_bytes)}{' '}{t('libérés,')}{' '}
            {result.skipped}{' '}{t('ignoré(s),')}{' '}{result.errors.length}{' '}{t('erreur(s).')}
          </p>
          {result.errors.length > 0 && (
            <ul className="mt-2 space-y-1 font-mono text-[11px] text-rose-600 dark:text-error">
              {result.errors.slice(0, 5).map(error => (
                <li key={error} className="truncate">
                  {error}
                </li>
              ))}
            </ul>
          )}
        </div>
      )}

      <div className="flex flex-wrap gap-2">
        {(
          [
            ['usage', t('Occupation'), Layers],
            ['large', t('Gros fichiers'), FileSearch],
            ['types', t('Types de fichiers'), HardDrive],
            ['duplicates', t('Doublons'), Copy],
            ['history', t('Historique'), History]
          ] as const
        ).map(([id, label, Icon]) => (
          <button
            key={id}
            onClick={() => setTab(id)}
            className={tab === id ? 'btn-primary' : 'btn-secondary'}
            type="button"
          >
            <Icon className="h-4 w-4" />
            {label}
          </button>
        ))}
      </div>

      {loading && (
        <div className="surface-soft flex min-h-[200px] flex-col items-center justify-center p-8">
          <div className="h-10 w-10 animate-spin rounded-full border-4 border-accent/20 border-t-accent" />
          <p className="mt-3 text-sm font-bold text-slate-600 dark:text-slate-300">{t('Analyse en cours…')}</p>
        </div>
      )}

      {!loading && tab === 'usage' && report && (
        <UsagePanel report={report} onOpen={openInExplorer} onDrill={setPath} />
      )}
      {!loading && tab === 'large' && (
        <LargeFilesPanel files={largeFiles} selected={selectedFiles} onToggle={toggleFile} onOpen={openInExplorer} />
      )}
      {!loading && tab === 'types' && <TypesPanel types={types} />}
      {!loading && tab === 'duplicates' && (
        <DuplicatesPanel groups={duplicates} selected={selectedFiles} onToggle={toggleFile} />
      )}
      {!loading && tab === 'history' && (
        <SnapshotsPanel snapshots={snapshots} onTake={handleTakeSnapshot} busy={loading} />
      )}

      {selectedFiles.length > 0 && (
        <div className="surface-strong sticky bottom-4 flex flex-wrap items-center justify-between gap-3 p-4">
          <p className="text-xs font-bold text-slate-700 dark:text-slate-200">
            {selectedFiles.length}{' '}{t('fichier(s) sélectionné(s) — suppression définitive')}
          </p>
          <div className="flex gap-2">
            {confirming && (
              <button onClick={() => setConfirming(false)} className="btn-secondary text-xs" type="button">
                {t('Annuler')}
              </button>
            )}
            <button onClick={handleDelete} disabled={loading} className="btn-primary text-xs" type="button">
              <Trash2 className="h-4 w-4" />
              {confirming ? t('Confirmer la suppression') : t('Supprimer')}
            </button>
          </div>
        </div>
      )}
    </div>
  )
}

function UsagePanel({
  report,
  onOpen,
  onDrill
}: {
  report: StorageAnalyzeReport
  onOpen: (path: string) => void
  onDrill: (path: string) => void
}) {
  const max = report.entries[0]?.size_bytes ?? 1

  return (
    <div className="surface-strong p-5">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div>
          <h3 className="font-heading text-base font-extrabold text-slate-950 dark:text-white">
            {report.root}
          </h3>
          <p className="text-xs font-semibold text-slate-500">
            {formatBytes(report.total_bytes)} — {report.total_files}{' '}{t('fichier(s) — analyse en')}{' '}
            {report.duration_ms}{' '}ms
          </p>
        </div>
        {report.truncated && (
          <span className="badge-warning">
            <AlertTriangle className="h-3 w-3" />
            {t('Analyse partielle')}
          </span>
        )}
      </div>

      <div className="mt-4 space-y-2">
        {report.entries.length === 0 && (
          <p className="text-sm font-semibold text-slate-500">{t('Aucun contenu lisible dans ce dossier.')}</p>
        )}
        {report.entries.map(entry => (
          <EntryRow key={entry.path} entry={entry} max={max} onOpen={onOpen} onDrill={onDrill} />
        ))}
      </div>
    </div>
  )
}

function EntryRow({
  entry,
  max,
  onOpen,
  onDrill
}: {
  entry: StorageEntry
  max: number
  onOpen: (path: string) => void
  onDrill: (path: string) => void
}) {
  const percent = max > 0 ? Math.max(1, Math.round((entry.size_bytes / max) * 100)) : 0

  return (
    <div className="rounded-lg border border-slate-200/70 p-3 dark:border-white/10">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <span className="truncate text-sm font-bold text-slate-900 dark:text-white">{entry.name}</span>
        <div className="flex items-center gap-2">
          <span className="text-xs font-bold text-slate-600 dark:text-slate-300">
            {formatBytes(entry.size_bytes)}
          </span>
          <button onClick={() => onOpen(entry.path)} className="icon-button h-7 w-7" type="button" aria-label={t('Ouvrir dans l\'Explorateur')}>
            <FolderOpen className="h-3.5 w-3.5" />
          </button>
          {entry.is_dir && (
            <button onClick={() => onDrill(entry.path)} className="icon-button h-7 w-7" type="button" aria-label={t('Analyser ce dossier')}>
              <ChevronRight className="h-3.5 w-3.5" />
            </button>
          )}
        </div>
      </div>
      <div className="mt-2 h-1.5 w-full overflow-hidden rounded-full bg-slate-200 dark:bg-white/10">
        <div className="h-full rounded-full bg-accent" style={{ width: `${percent}%` }} />
      </div>
      <p className="mt-1 text-[11px] font-semibold text-slate-500">
        {entry.is_dir ? `${entry.file_count} fichier(s)` : t('Fichier')}
      </p>
    </div>
  )
}

function LargeFilesPanel({
  files,
  selected,
  onToggle,
  onOpen
}: {
  files: LargeFile[]
  selected: string[]
  onToggle: (path: string) => void
  onOpen: (path: string) => void
}) {
  if (files.length === 0) {
    return (
      <div className="surface-strong p-5">
        <p className="text-sm font-semibold text-slate-500">{t('Aucun fichier volumineux trouvé.')}</p>
      </div>
    )
  }

  return (
    <div className="surface-strong p-5">
      <h3 className="font-heading text-base font-extrabold text-slate-950 dark:text-white">
        {t('Fichiers de plus de 50 Mo')}
      </h3>
      <div className="mt-4 space-y-2">
        {files.map(file => (
          <label
            key={file.path}
            className="flex items-center gap-3 rounded-lg border border-slate-200/70 p-3 dark:border-white/10"
          >
            <input
              type="checkbox"
              className="h-4 w-4 accent-slate-900 dark:accent-white"
              checked={selected.includes(file.path)}
              onChange={() => onToggle(file.path)}
            />
            <div className="min-w-0 flex-1">
              <p className="truncate text-sm font-bold text-slate-900 dark:text-white">{file.name}</p>
              <p className="truncate font-mono text-[11px] text-slate-500">{file.path}</p>
            </div>
            <span className="shrink-0 text-xs font-bold text-slate-600 dark:text-slate-300">
              {formatBytes(file.size_bytes)}
            </span>
            <button onClick={() => onOpen(file.path)} className="icon-button h-7 w-7" type="button" aria-label={t('Ouvrir')}>
              <FolderOpen className="h-3.5 w-3.5" />
            </button>
          </label>
        ))}
      </div>
    </div>
  )
}

function TypesPanel({ types }: { types: FileTypeReport[] }) {
  const total = types.reduce((sum, item) => sum + item.size_bytes, 0)

  return (
    <div className="surface-strong p-5">
      <h3 className="font-heading text-base font-extrabold text-slate-950 dark:text-white">
        {t('Répartition par type')}
      </h3>
      {types.length === 0 && <p className="mt-3 text-sm font-semibold text-slate-500">{t('Aucune donnée.')}</p>}
      <div className="mt-4 space-y-2">
        {types.map(item => {
          const percent = total > 0 ? Math.round((item.size_bytes / total) * 100) : 0
          return (
            <div key={item.extension} className="rounded-lg border border-slate-200/70 p-3 dark:border-white/10">
              <div className="flex items-center justify-between">
                <span className="font-mono text-xs font-bold text-slate-900 dark:text-white">
                  {item.extension}
                </span>
                <span className="text-xs font-bold text-slate-600 dark:text-slate-300">
                  {formatBytes(item.size_bytes)} — {item.file_count}{' '}{t('fichier(s)')}
                </span>
              </div>
              <div className="mt-2 h-1.5 w-full overflow-hidden rounded-full bg-slate-200 dark:bg-white/10">
                <div className="h-full rounded-full bg-accent" style={{ width: `${Math.max(1, percent)}%` }} />
              </div>
            </div>
          )
        })}
      </div>
    </div>
  )
}

function SnapshotsPanel({
  snapshots,
  onTake,
  busy
}: {
  snapshots: StorageSnapshot[]
  onTake: () => void
  busy: boolean
}) {
  const first = snapshots[0]
  const last = snapshots[snapshots.length - 1]

  return (
    <div className="surface-strong p-5">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h3 className="font-heading text-base font-extrabold text-slate-950 dark:text-white">
            {t("Historique d'occupation")}
          </h3>
          <p className="mt-1 text-xs font-semibold text-slate-500">
            {snapshots.length}{' '}{t('instantané(s) pour ce dossier. Les instantanés restent locaux.')}
          </p>
        </div>
        <button onClick={onTake} disabled={busy} className="btn-secondary text-xs" type="button">
          <History className="h-4 w-4" />
          {t('Prendre un instantané')}
        </button>
      </div>

      {first && last && first.id !== last.id && (
        <div className="mt-4 rounded-lg border border-slate-200/70 p-3 dark:border-white/10">
          <p className="text-xs font-bold uppercase tracking-[0.12em] text-slate-500">{t('Évolution')}</p>
          <p className="mt-1 text-lg font-extrabold text-slate-950 dark:text-white">
            {last.total_bytes >= first.total_bytes ? '+' : '-'}
            {formatBytes(Math.abs(last.total_bytes - first.total_bytes))}
            <span className="ml-2 text-xs font-semibold text-slate-500">
              {t('depuis le')}{' '}{formatDate(first.taken_at)}
            </span>
          </p>
        </div>
      )}

      {snapshots.length === 0 && (
        <p className="mt-4 text-sm font-semibold text-slate-500">
          {t("Aucun instantané. Prenez-en un pour suivre l'évolution de ce dossier.")}
        </p>
      )}

      <div className="mt-4 space-y-2">
        {[...snapshots].reverse().map(snapshot => {
          const previous = snapshots[snapshots.indexOf(snapshot) - 1]
          const delta = previous ? snapshot.total_bytes - previous.total_bytes : 0
          return (
            <div
              key={snapshot.id}
              className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-slate-200/70 p-3 dark:border-white/10"
            >
              <div>
                <p className="text-sm font-bold text-slate-900 dark:text-white">
                  {formatBytes(snapshot.total_bytes)}
                  <span className="ml-2 text-xs font-semibold text-slate-500">
                    {snapshot.total_files}{' '}{t('fichier(s)')}
                  </span>
                </p>
                <p className="text-[11px] font-semibold text-slate-500">
                  {formatDate(snapshot.taken_at)}
                </p>
              </div>
              {previous && (
                <span className={delta <= 0 ? 'badge-success' : 'badge-warning'}>
                  {delta <= 0 ? '' : '+'}
                  {formatBytes(Math.abs(delta))}
                </span>
              )}
            </div>
          )
        })}
      </div>
    </div>
  )
}

function DuplicatesPanel({
  groups,
  selected,
  onToggle
}: {
  groups: DuplicateGroup[]
  selected: string[]
  onToggle: (path: string) => void
}) {
  if (groups.length === 0) {
    return (
      <div className="surface-strong p-5">
        <p className="text-sm font-semibold text-slate-500">{t('Aucun doublon détecté.')}</p>
      </div>
    )
  }

  return (
    <div className="space-y-3">
      {groups.map(group => (
        <div key={`${group.hash}-${group.size_bytes}`} className="surface-strong p-5">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <h3 className="font-heading text-sm font-extrabold text-slate-950 dark:text-white">
              {group.paths.length}{' '}{t('copies —')}{' '}{formatBytes(group.size_bytes)}{' '}{t('chacune')}
            </h3>
            <span className="badge-warning">{formatBytes(group.wasted_bytes)}{' '}{t('récupérables')}</span>
          </div>
          {group.partial_hash && (
            <p className="mt-1 text-[11px] font-semibold text-slate-500">
              {t('Empreinte partielle (fichier volumineux) : vérifiez avant suppression.')}
            </p>
          )}
          <div className="mt-3 space-y-2">
            {group.paths.map((filePath, index) => (
              <label
                key={filePath}
                className="flex items-center gap-3 rounded-lg border border-slate-200/70 p-2.5 dark:border-white/10"
              >
                <input
                  type="checkbox"
                  className="h-4 w-4 accent-slate-900 dark:accent-white"
                  checked={selected.includes(filePath)}
                  onChange={() => onToggle(filePath)}
                />
                <span className="truncate font-mono text-[11px] text-slate-600 dark:text-slate-300">
                  {filePath}
                </span>
                {index === 0 && <span className="badge-success shrink-0">{t('Conserver')}</span>}
              </label>
            ))}
          </div>
        </div>
      ))}
    </div>
  )
}
