import { useCallback, useEffect, useMemo, useState } from 'react'
import {
  AlertTriangle,
  CheckCircle2,
  Lock,
  RefreshCw,
  ShieldAlert,
  Sparkles,
  Trash2,
  X
} from 'lucide-react'
import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import type {
  CleanupCatalogInfo,
  CleanupReceipt,
  CleanupRuleReport,
  CleanupScanReport
} from '../types'
import { formatBytes, riskBadgeClass, riskLabel } from '../utils/format'
import { showToast } from './ToastContainer'
import { errorText, t } from '../i18n'

interface ProgressPayload {
  rule_id: string
  status: string
}

export default function CleanupView({ isAdmin }: { isAdmin: boolean }) {
  const [catalog, setCatalog] = useState<CleanupCatalogInfo | null>(null)
  const [report, setReport] = useState<CleanupScanReport | null>(null)
  const [selected, setSelected] = useState<Record<string, boolean>>({})
  const [scanning, setScanning] = useState(false)
  const [cleaning, setCleaning] = useState(false)
  const [confirming, setConfirming] = useState(false)
  const [receipt, setReceipt] = useState<CleanupReceipt | null>(null)
  const [runningRule, setRunningRule] = useState<string | null>(null)
  const [exclusions, setExclusions] = useState<string[]>([])
  const [newExclusion, setNewExclusion] = useState('')

  const loadCatalog = useCallback(async () => {
    try {
      const info = await invoke<CleanupCatalogInfo>('cleanup_catalog_info')
      setCatalog(info)
    } catch (e) {
      console.error(e)
      showToast(t('Catalogue de règles indisponible : {e}', { e: errorText(e) }), 'error')
    }
  }, [])

  const loadExclusions = useCallback(async () => {
    try {
      setExclusions(await invoke<string[]>('cleanup_get_exclusions'))
    } catch (e) {
      console.error(e)
    }
  }, [])

  const runScan = useCallback(async () => {
    setScanning(true)
    setReceipt(null)
    try {
      const result = await invoke<CleanupScanReport>('cleanup_scan')
      setReport(result)
      setSelected(prev => {
        const next: Record<string, boolean> = {}
        for (const rule of result.rules) {
          next[rule.id] = prev[rule.id] ?? rule.default_selected
        }
        return next
      })
    } catch (e) {
      console.error(e)
      showToast(t('Analyse impossible : {e}', { e: errorText(e) }), 'error')
    } finally {
      setScanning(false)
    }
  }, [])

  useEffect(() => {
    void loadCatalog()
    void loadExclusions()
    void runScan()
  }, [loadCatalog, loadExclusions, runScan])

  useEffect(() => {
    const unlisten = listen<ProgressPayload>('cleanup-progress', event => {
      const { rule_id, status } = event.payload
      setRunningRule(status === 'running' ? rule_id : null)
    })
    return () => {
      void unlisten.then(fn => fn())
    }
  }, [])

  const rulesByCategory = useMemo(() => {
    if (!report) return []
    const groups = new Map<string, CleanupRuleReport[]>()
    for (const rule of report.rules) {
      const list = groups.get(rule.category) ?? []
      list.push(rule)
      groups.set(rule.category, list)
    }
    return [...groups.entries()].sort((a, b) => a[0].localeCompare(b[0]))
  }, [report])

  const selectableRules = useMemo(() => {
    if (!report) return []
    return report.rules.filter(rule => selected[rule.id] && isSelectable(rule, isAdmin))
  }, [report, selected, isAdmin])

  const selectedBytes = useMemo(
    () => selectableRules.reduce((total, rule) => total + rule.estimated_bytes, 0),
    [selectableRules]
  )

  const handleToggle = (rule: CleanupRuleReport, checked: boolean) => {
    setSelected(prev => ({ ...prev, [rule.id]: checked }))
    setConfirming(false)
  }

  const handleClean = async () => {
    if (selectableRules.length === 0) {
      showToast(t('Sélectionnez au moins une zone à nettoyer.'), 'error')
      return
    }
    if (!confirming) {
      setConfirming(true)
      return
    }

    setConfirming(false)
    setCleaning(true)
    try {
      const result = await invoke<CleanupReceipt>('cleanup_execute', {
        ids: selectableRules.map(rule => rule.id),
        confirm: true
      })
      setReceipt(result)
      showToast(
        t('{v0} supprimés ({total_deleted_files} fichiers).', { v0: formatBytes(result.total_deleted_bytes), total_deleted_files: result.total_deleted_files }),
        result.total_errors > 0 ? 'error' : 'success'
      )
      await runScan()
    } catch (e) {
      console.error(e)
      showToast(t('Nettoyage refusé ou interrompu : {e}', { e: errorText(e) }), 'error')
    } finally {
      setCleaning(false)
      setRunningRule(null)
    }
  }

  const handleCancel = async () => {
    try {
      await invoke('cleanup_cancel')
      showToast(t('Annulation demandée.'), 'info')
    } catch (e) {
      console.error(e)
    }
  }

  const handleAddExclusion = async () => {
    const value = newExclusion.trim()
    if (!value) return
    try {
      const updated = await invoke<string[]>('cleanup_set_exclusions', {
        patterns: [...exclusions, value]
      })
      setExclusions(updated)
      setNewExclusion('')
      showToast(t('Exclusion enregistrée. Relancez l’analyse.'), 'info')
    } catch (e) {
      showToast(t('Exclusion refusée : {e}', { e: errorText(e) }), 'error')
    }
  }

  const handleRemoveExclusion = async (pattern: string) => {
    try {
      const updated = await invoke<string[]>('cleanup_set_exclusions', {
        patterns: exclusions.filter(item => item !== pattern)
      })
      setExclusions(updated)
    } catch (e) {
      showToast(t('Suppression impossible : {e}', { e: errorText(e) }), 'error')
    }
  }

  return (
    <div className="space-y-5 pb-24">
      <div>
        <div className="flex flex-col gap-4 lg:flex-row lg:items-end lg:justify-between">
          <div className="min-w-0 flex-1">
            <h1 className="page-title">{t('Centre de nettoyage')}</h1>
            <p className="page-copy mt-2">
              {t('Analyse non destructive, sélection explicite, puis suppression contrôlée. Seules les règles du catalogue embarqué peuvent être exécutées : aucun chemin libre n’est accepté depuis l’interface.')}
            </p>
            {catalog && (
              <p className="mt-2 text-xs font-semibold text-slate-500">
                {t('Catalogue v')}{catalog.catalog_version} — {catalog.rule_count}{' '}{t('règles,')}{' '}
                {catalog.categories.length}{' '}{t('catégories')}
              </p>
            )}
          </div>
          <div className="flex flex-wrap gap-2 lg:shrink-0">
            <button onClick={runScan} disabled={scanning || cleaning} className="btn-secondary" type="button">
              <RefreshCw className={`h-4 w-4 ${scanning ? 'animate-spin' : ''}`} />
              {scanning ? t('Analyse...') : t('Analyser')}
            </button>
            {cleaning && (
              <button onClick={handleCancel} className="btn-secondary" type="button">
                <X className="h-4 w-4" />
                {t('Annuler')}
              </button>
            )}
          </div>
        </div>
      </div>

      {receipt && <ReceiptPanel receipt={receipt} onDismiss={() => setReceipt(null)} />}

      <div className="grid gap-5 xl:grid-cols-[minmax(0,1fr)_340px]">
        <section className="space-y-5">
          {scanning && !report && (
            <div className="surface-soft flex min-h-[320px] flex-col items-center justify-center p-8 text-center">
              <div className="h-12 w-12 animate-spin rounded-full border-4 border-accent/20 border-t-accent" />
              <p className="mt-4 text-sm font-bold text-slate-600 dark:text-slate-300">
                {t('Analyse des zones nettoyables en cours…')}
              </p>
            </div>
          )}

          {rulesByCategory.map(([category, rules]) => (
            <div key={category} className="surface-strong p-5">
              <h3 className="font-heading text-base font-extrabold capitalize text-slate-950 dark:text-white">
                {t(category)}
              </h3>
              <div className="mt-4 space-y-2">
                {rules.map(rule => {
                  const locked = !isSelectable(rule, isAdmin)
                  const isRunning = runningRule === rule.id
                  return (
                    <label
                      key={rule.id}
                      className={`flex items-start gap-3 rounded-lg border p-3 transition ${
                        locked
                          ? 'border-slate-200/60 bg-slate-50/60 opacity-70 dark:border-white/5 dark:bg-white/[0.02]'
                          : 'border-slate-200/80 bg-white/70 hover:border-slate-300 dark:border-white/10 dark:bg-white/[0.04]'
                      }`}
                    >
                      <input
                        type="checkbox"
                        className="mt-1 h-4 w-4 accent-slate-900 dark:accent-white"
                        checked={Boolean(selected[rule.id]) && !locked}
                        disabled={locked || cleaning}
                        onChange={event => handleToggle(rule, event.target.checked)}
                      />
                      <div className="min-w-0 flex-1">
                        <div className="flex flex-wrap items-center gap-2">
                          <span className="text-sm font-extrabold text-slate-950 dark:text-white">
                            {t(rule.name)}
                          </span>
                          <span className={riskBadgeClass(rule.risk)}>{riskLabel(rule.risk)}</span>
                          {rule.requires_admin && (
                            <span className="badge-warning">
                              <Lock className="h-3 w-3" />
                              {t('Administrateur')}
                            </span>
                          )}
                          {isRunning && <span className="badge-warning">{t('En cours…')}</span>}
                        </div>
                        <p className="mt-1 text-xs leading-5 text-slate-600 dark:text-slate-400">
                          {t(rule.description)}
                        </p>
                        <div className="mt-2 flex flex-wrap items-center gap-3 text-xs font-semibold text-slate-500">
                          {rule.estimate_measurable ? (
                            <>
                              <span>{formatBytes(rule.estimated_bytes)}{' '}{t('estimés')}</span>
                              <span>{rule.file_count}{' '}{t('fichier(s)')}</span>
                            </>
                          ) : (
                            <span>{t('Volume non mesurable avant exécution')}</span>
                          )}
                          {rule.requires_process_closed && (
                            <span>{t('Fermer')}{' '}{rule.requires_process_closed}</span>
                          )}
                        </div>
                        {rule.unavailable_reason && (
                          <p className="mt-2 flex items-center gap-1.5 text-xs font-semibold text-amber-700 dark:text-warning">
                            <AlertTriangle className="h-3.5 w-3.5" />
                            {t(rule.unavailable_reason)}
                          </p>
                        )}
                      </div>
                    </label>
                  )
                })}
              </div>
            </div>
          ))}
        </section>

        <aside className="space-y-5">
          <div className="surface-strong p-5">
            <h3 className="font-heading text-base font-extrabold text-slate-950 dark:text-white">
              {t('Sélection')}
            </h3>
            <p className="mt-3 text-3xl font-extrabold text-teal-700 dark:text-accent">
              {formatBytes(selectedBytes)}
            </p>
            <p className="mt-1 text-xs font-semibold text-slate-500">
              {selectableRules.length}{' '}{t('règle(s) sélectionnée(s) — estimation, pas une garantie.')}
            </p>

            {confirming && (
              <div role="alert" className="mt-4 space-y-3 rounded-lg border border-warning/40 p-3">
                <p className="flex items-start gap-2 text-xs font-semibold text-slate-700 dark:text-slate-300">
                  <ShieldAlert className="mt-0.5 h-4 w-4 shrink-0 text-warning" />
                  {t('Supprimer définitivement les fichiers de')}{' '}{selectableRules.length}{' '}{t('règle(s) ? Les fichiers verrouillés seront ignorés et comptabilisés.')}
                </p>
                <button onClick={() => setConfirming(false)} className="btn-secondary w-full text-xs" type="button">
                  {t('Annuler')}
                </button>
              </div>
            )}

            <button
              onClick={handleClean}
              disabled={cleaning || scanning || selectableRules.length === 0}
              className="btn-primary mt-4 w-full py-3"
              type="button"
            >
              {cleaning ? (
                <span className="h-4 w-4 animate-spin rounded-full border-2 border-current border-t-transparent" />
              ) : (
                <Trash2 className="h-4 w-4" />
              )}
              {cleaning ? t('Nettoyage...') : confirming ? t('Confirmer la suppression') : t('Nettoyer')}
            </button>
          </div>

          <div className="surface-strong p-5">
            <h3 className="font-heading text-base font-extrabold text-slate-950 dark:text-white">
              {t('Exclusions')}
            </h3>
            <p className="mt-1 text-xs leading-5 text-slate-500">
              {t('Motifs de chemin ou de nom (ex.')}{' '}<code>{'C:\\Users\\*\\Documents'}</code>{t('). Ils ne peuvent que réduire le périmètre nettoyé.')}
            </p>
            <div className="mt-3 flex gap-2">
              <input
                value={newExclusion}
                onChange={event => setNewExclusion(event.target.value)}
                placeholder={t('Motif à exclure')}
                className="input-field text-xs"
              />
              <button onClick={handleAddExclusion} className="btn-secondary px-3 text-xs" type="button">
                {t('Ajouter')}
              </button>
            </div>
            {exclusions.length > 0 && (
              <ul className="mt-3 space-y-1">
                {exclusions.map(pattern => (
                  <li
                    key={pattern}
                    className="flex items-center justify-between gap-2 rounded-md border border-slate-200/70 px-2 py-1 text-xs dark:border-white/10"
                  >
                    <span className="truncate font-mono">{pattern}</span>
                    <button
                      onClick={() => handleRemoveExclusion(pattern)}
                      className="text-slate-400 hover:text-rose-500"
                      type="button"
                      aria-label={t('Retirer {pattern}', { pattern })}
                    >
                      <X className="h-3.5 w-3.5" />
                    </button>
                  </li>
                ))}
              </ul>
            )}
          </div>
        </aside>
      </div>
    </div>
  )
}

function isSelectable(rule: CleanupRuleReport, isAdmin: boolean): boolean {
  if (!rule.available) return false
  if (rule.requires_admin && !isAdmin) return false
  if (rule.process_running) return false
  return true
}

function ReceiptPanel({ receipt, onDismiss }: { receipt: CleanupReceipt; onDismiss: () => void }) {
  const partial = receipt.total_errors > 0 || receipt.cancelled || receipt.timed_out

  return (
    <div className="surface-strong p-5">
      <div className="flex items-start justify-between gap-4">
        <div className="flex items-center gap-3">
          <div
            className={`flex h-10 w-10 items-center justify-center rounded-lg border ${
              partial
                ? 'border-warning/30 bg-warning/10 text-warning'
                : 'border-success/30 bg-success/10 text-success'
            }`}
          >
            {partial ? <AlertTriangle className="h-5 w-5" /> : <CheckCircle2 className="h-5 w-5" />}
          </div>
          <div>
            <h3 className="font-heading text-base font-extrabold text-slate-950 dark:text-white">
              {t('Bilan réel du nettoyage')}
            </h3>
            <p className="text-xs font-semibold text-slate-500">
              {receipt.duration_secs} s — {receipt.rules.length}{' '}{t('règle(s) traitée(s)')}
            </p>
          </div>
        </div>
        <button onClick={onDismiss} className="icon-button" type="button" aria-label={t('Fermer le bilan')}>
          <X className="h-4 w-4" />
        </button>
      </div>

      <div className="mt-4 grid gap-3 sm:grid-cols-4">
        <Metric label={t('Estimé')} value={formatBytes(receipt.total_estimated_bytes)} />
        <Metric label={t('Supprimé')} value={formatBytes(receipt.total_deleted_bytes)} highlight />
        <Metric label={t('Fichiers supprimés')} value={String(receipt.total_deleted_files)} />
        <Metric label={t('Ignorés / erreurs')} value={`${receipt.total_skipped_files} / ${receipt.total_errors}`} />
      </div>

      <div className="mt-4 space-y-2">
        {receipt.rules.map(rule => (
          <div
            key={rule.id}
            className="rounded-lg border border-slate-200/70 p-3 text-xs dark:border-white/10"
          >
            <div className="flex flex-wrap items-center justify-between gap-2">
              <span className="font-bold text-slate-900 dark:text-white">{t(rule.name)}</span>
              <span
                className={
                  rule.status === 'cleaned'
                    ? 'badge-success'
                    : rule.status === 'skipped'
                      ? 'badge-warning'
                      : 'badge-error'
                }
              >
                {rule.status === 'cleaned'
                  ? t('Nettoyé')
                  : rule.status === 'skipped'
                    ? t('Ignoré')
                    : rule.status === 'partial'
                      ? t('Partiel')
                      : t('Échec')}
              </span>
            </div>
            <p className="mt-1 text-slate-500">
              {formatBytes(rule.deleted_bytes)}{' '}{t('supprimés sur')}{' '}{formatBytes(rule.estimated_bytes)} —{' '}
              {rule.deleted_files}{' '}{t('fichier(s),')}{' '}{rule.skipped_files}{' '}{t('ignoré(s),')}{' '}{rule.error_count}{' '}
              {t('erreur(s)')}
            </p>
            {rule.reason && <p className="mt-1 font-semibold text-amber-700 dark:text-warning">{rule.reason}</p>}
            {rule.errors.length > 0 && (
              <ul className="mt-2 space-y-1 font-mono text-[11px] text-rose-600 dark:text-error">
                {rule.errors.slice(0, 5).map(error => (
                  <li key={error} className="truncate">
                    {error}
                  </li>
                ))}
              </ul>
            )}
          </div>
        ))}
      </div>

      <p className="mt-4 flex items-center gap-2 text-xs font-semibold text-slate-500">
        <Sparkles className="h-3.5 w-3.5" />
        {t('Ce bilan est journalisé dans l’espace Historique.')}
      </p>
    </div>
  )
}

function Metric({ label, value, highlight }: { label: string; value: string; highlight?: boolean }) {
  return (
    <div className="rounded-lg border border-slate-200/70 bg-slate-50 p-3 dark:border-white/10 dark:bg-white/[0.04]">
      <p className="text-[11px] font-bold uppercase tracking-[0.12em] text-slate-500">{label}</p>
      <p
        className={`mt-1 text-lg font-extrabold ${
          highlight ? 'text-teal-700 dark:text-accent' : 'text-slate-950 dark:text-white'
        }`}
      >
        {value}
      </p>
    </div>
  )
}
