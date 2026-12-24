import { useCallback, useEffect, useMemo, useState } from 'react'
import { AlertTriangle, Lock, Play, Search, ShieldCheck, Square, Wrench } from 'lucide-react'
import { invoke } from '@tauri-apps/api/core'
import type {
  ScheduledTaskEntry,
  StartupEntry,
  TweakApplyResult,
  WindowsAppPackage,
  WindowsService,
  WindowsTweak
} from '../types'
import { riskBadgeClass, riskLabel } from '../utils/format'
import { showToast } from './ToastContainer'
import { errorText, t, valueLabel } from '../i18n'
import { PageHeader } from './ui'

type ToolkitTab = 'tweaks' | 'services' | 'apps' | 'startup' | 'tasks'

const titles: Record<ToolkitTab, [string, string]> = {
  tweaks: ['Réglages Windows', 'Réglages documentés et réversibles : l’état précédent est sauvegardé avant chaque modification. Aucune protection de Windows n’est affaiblie.'],
  services: ['Services Windows', 'Les services critiques du système sont protégés : ils ne peuvent être ni arrêtés ni reconfigurés depuis NeoGet.'],
  apps: ['Applications intégrées', 'Applications du Microsoft Store et composants fournis avec Windows, pour l’utilisateur courant.'],
  startup: ['Démarrage', 'Programmes lancés à l’ouverture de session. Une entrée désactivée reste réactivable.'],
  tasks: ['Tâches planifiées', 'Tâches ajoutées par les logiciels. Celles de Windows ne sont pas listées.']
}

export default function WindowsToolkitView({
  activeTab,
  isAdmin,
  onOpenHistory
}: {
  activeTab: ToolkitTab
  isAdmin: boolean
  onOpenHistory?: () => void
}) {
  const [tweaks, setTweaks] = useState<WindowsTweak[]>([])
  const [windowsApps, setWindowsApps] = useState<WindowsAppPackage[]>([])
  const [services, setServices] = useState<WindowsService[]>([])
  const [startupEntries, setStartupEntries] = useState<StartupEntry[]>([])
  const [scheduledTasks, setScheduledTasks] = useState<ScheduledTaskEntry[]>([])
  const [loading, setLoading] = useState<Partial<Record<ToolkitTab, boolean>>>({})
  const [busyId, setBusyId] = useState<string | null>(null)
  const [query, setQuery] = useState('')
  const [confirmPackage, setConfirmPackage] = useState<string | null>(null)

  const setTabLoading = (tab: ToolkitTab, value: boolean) => {
    setLoading(prev => ({ ...prev, [tab]: value }))
  }

  const fetchTweaks = useCallback(async () => {
    setTabLoading('tweaks', true)
    try {
      setTweaks(await invoke<WindowsTweak[]>('get_windows_tweaks'))
    } catch (e) {
      console.error(e)
      showToast(t('Impossible de lire les optimisations : {e}', { e: errorText(e) }), 'error')
    } finally {
      setTabLoading('tweaks', false)
    }
  }, [])

  const fetchWindowsApps = useCallback(async () => {
    setTabLoading('apps', true)
    try {
      setWindowsApps(await invoke<WindowsAppPackage[]>('list_windows_app_packages'))
    } catch (e) {
      console.error(e)
      showToast(t('Impossible de lister les apps Windows : {e}', { e: errorText(e) }), 'error')
    } finally {
      setTabLoading('apps', false)
    }
  }, [])

  const fetchServices = useCallback(async () => {
    setTabLoading('services', true)
    try {
      setServices(await invoke<WindowsService[]>('list_windows_services'))
    } catch (e) {
      console.error(e)
      showToast(t('Impossible de lister les services : {e}', { e: errorText(e) }), 'error')
    } finally {
      setTabLoading('services', false)
    }
  }, [])

  const fetchStartupEntries = useCallback(async () => {
    setTabLoading('startup', true)
    try {
      setStartupEntries(await invoke<StartupEntry[]>('list_startup_entries'))
    } catch (e) {
      console.error(e)
      showToast(t('Impossible de lire le démarrage : {e}', { e: errorText(e) }), 'error')
    } finally {
      setTabLoading('startup', false)
    }
  }, [])

  const fetchScheduledTasks = useCallback(async () => {
    setTabLoading('tasks', true)
    try {
      setScheduledTasks(await invoke<ScheduledTaskEntry[]>('list_scheduled_tasks'))
    } catch (e) {
      console.error(e)
      showToast(t('Impossible de lire les tâches planifiées : {e}', { e: errorText(e) }), 'error')
    } finally {
      setTabLoading('tasks', false)
    }
  }, [])

  useEffect(() => {
    setQuery('')
    if (activeTab === 'tweaks') void fetchTweaks()
    if (activeTab === 'services') void fetchServices()
    if (activeTab === 'apps') void fetchWindowsApps()
    if (activeTab === 'startup') void fetchStartupEntries()
    if (activeTab === 'tasks') void fetchScheduledTasks()
  }, [activeTab, fetchTweaks, fetchServices, fetchWindowsApps, fetchStartupEntries, fetchScheduledTasks])

  const tweaksByCategory = useMemo(() => {
    const groups = new Map<string, WindowsTweak[]>()
    for (const tweak of tweaks) {
      const list = groups.get(tweak.category) ?? []
      list.push(tweak)
      groups.set(tweak.category, list)
    }
    return [...groups.entries()].sort((a, b) => a[0].localeCompare(b[0]))
  }, [tweaks])

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase()
    const match = (value: string) => !q || value.toLowerCase().includes(q)
    return {
      // Les composants système, souvent nommés par un identifiant, passent après les applications.
      apps: windowsApps.filter(app => match(app.name) || match(app.publisher)).sort((a, b) => Number(b.removable) - Number(a.removable)),
      startup: startupEntries.filter(entry => match(entry.name) || match(entry.command)),
      tasks: scheduledTasks.filter(task => match(task.task_name) || match(task.task_path)),
      services: services.filter(
        service => match(service.display_name) || match(service.name) || match(service.state)
      )
    }
  }, [query, windowsApps, startupEntries, scheduledTasks, services])

  const handleTweakToggle = async (tweak: WindowsTweak) => {
    const next = !tweak.enabled
    setBusyId(tweak.id)
    try {
      const result = await invoke<TweakApplyResult>('apply_windows_tweak', { id: tweak.id, enabled: next })
      setTweaks(prev => prev.map(item => (item.id === tweak.id ? { ...item, enabled: next } : item)))
      showToast(t('{message} Sauvegarde {backup_id} créée.', { message: result.message, backup_id: result.backup_id }), 'success')
    } catch (e) {
      console.error(e)
      showToast(t('Optimisation refusée : {e}', { e: errorText(e) }), 'error')
      await fetchTweaks()
    } finally {
      setBusyId(null)
    }
  }

  const handleServiceStartMode = async (service: WindowsService, mode: 'auto' | 'manual') => {
    setBusyId(service.name)
    try {
      const message = await invoke<string>('set_service_start_type', {
        name: service.name,
        startMode: mode
      })
      setServices(prev =>
        prev.map(item => (item.name === service.name ? { ...item, start_mode: mode } : item))
      )
      showToast(message, 'success')
    } catch (e) {
      console.error(e)
      showToast(t('Modification refusée : {e}', { e: errorText(e) }), 'error')
    } finally {
      setBusyId(null)
    }
  }

  const handleServiceStart = async (service: WindowsService) => {
    setBusyId(service.name)
    try {
      const message = await invoke<string>('start_windows_service', { name: service.name })
      await fetchServices()
      showToast(message, 'success')
    } catch (e) {
      showToast(t('Démarrage impossible : {e}', { e: errorText(e) }), 'error')
    } finally {
      setBusyId(null)
    }
  }

  const handleServiceStop = async (service: WindowsService) => {
    setBusyId(service.name)
    try {
      const message = await invoke<string>('stop_windows_service', { name: service.name })
      await fetchServices()
      showToast(message, 'success')
    } catch (e) {
      showToast(t('Arrêt impossible : {e}', { e: errorText(e) }), 'error')
    } finally {
      setBusyId(null)
    }
  }

  const handleRestartExplorer = async () => {
    setBusyId('explorer')
    try {
      const message = await invoke<string>('restart_explorer_shell')
      showToast(message, 'success')
    } catch (e) {
      showToast(t('Redémarrage de l\'Explorateur impossible : {e}', { e: errorText(e) }), 'error')
    } finally {
      setBusyId(null)
    }
  }

  const handleRemovePackage = async (app: WindowsAppPackage) => {
    setBusyId(app.package_full_name)
    try {
      const message = await invoke<string>('remove_windows_app_package', { package: app.package_full_name })
      setWindowsApps(prev => prev.filter(item => item.package_full_name !== app.package_full_name))
      setConfirmPackage(null)
      showToast(message, 'success')
    } catch (e) {
      console.error(e)
      showToast(t('Suppression impossible : {e}', { e: errorText(e) }), 'error')
    } finally {
      setBusyId(null)
    }
  }

  const handleStartupToggle = async (entry: StartupEntry) => {
    const next = !entry.enabled
    setBusyId(entry.id)
    try {
      const message = await invoke<string>('set_startup_entry_enabled', { entry, enabled: next })
      setStartupEntries(prev => prev.map(item => (item.id === entry.id ? { ...item, enabled: next } : item)))
      showToast(message, 'success')
    } catch (e) {
      console.error(e)
      showToast(t('Mise à jour du démarrage impossible : {e}', { e: errorText(e) }), 'error')
    } finally {
      setBusyId(null)
    }
  }

  const handleTaskToggle = async (task: ScheduledTaskEntry) => {
    const next = !task.enabled
    setBusyId(task.id)
    try {
      const message = await invoke<string>('set_scheduled_task_enabled', {
        taskName: task.task_name,
        taskPath: task.task_path,
        enabled: next
      })
      setScheduledTasks(prev =>
        prev.map(item =>
          item.id === task.id ? { ...item, enabled: next, state: next ? 'Ready' : 'Disabled' } : item
        )
      )
      showToast(message, 'success')
    } catch (e) {
      console.error(e)
      showToast(t('Mise à jour de la tâche impossible : {e}', { e: errorText(e) }), 'error')
    } finally {
      setBusyId(null)
    }
  }

  const isLoading = Boolean(loading[activeTab])

  return (
    <div className="space-y-5 pb-24">
      <PageHeader title={t(titles[activeTab][0])} description={t(titles[activeTab][1])}>
        {activeTab === 'tweaks' && (
          <button onClick={handleRestartExplorer} disabled={busyId !== null} className="btn-secondary" type="button">
            <Wrench className="h-4 w-4" />
            {t('Redémarrer l’Explorateur')}
          </button>
        )}
        {onOpenHistory && activeTab !== 'apps' && (
          <button onClick={onOpenHistory} className="btn-secondary" type="button">
            <ShieldCheck className="h-4 w-4" />
            {t('Restaurations')}
          </button>
        )}
      </PageHeader>

      {activeTab !== 'tweaks' && (
        <div className="relative max-w-md">
          <Search className="pointer-events-none absolute left-3 top-1/2 h-4 w-4 -translate-y-1/2 text-slate-400" />
          <input
            value={query}
            onChange={event => setQuery(event.target.value)}
            placeholder={t('Filtrer…')}
            className="input-field pl-9"
          />
        </div>
      )}

      {isLoading && (
        <div className="surface-soft flex min-h-[200px] flex-col items-center justify-center p-8">
          <div className="h-10 w-10 animate-spin rounded-full border-4 border-accent/20 border-t-accent" />
          <p className="mt-3 text-sm font-bold text-slate-600 dark:text-slate-300">{t('Chargement…')}</p>
        </div>
      )}

      {!isLoading && activeTab === 'tweaks' && (
        <div className="space-y-4">
          {tweaksByCategory.length === 0 && (
            <p className="text-sm font-semibold text-slate-500">{t('Aucune optimisation disponible.')}</p>
          )}
          {tweaksByCategory.map(([category, items]) => (
            <div key={category} className="surface-strong p-5">
              <h3 className="font-heading text-base font-extrabold text-slate-950 dark:text-white">
                {t(category)}
              </h3>
              <div className="mt-4 space-y-2">
                {items.map(tweak => {
                  const locked = tweak.requires_admin && !isAdmin
                  return (
                    <div
                      key={tweak.id}
                      className="flex items-start justify-between gap-4 rounded-lg border border-slate-200/80 p-3 dark:border-white/10"
                    >
                      <div className="min-w-0">
                        <div className="flex flex-wrap items-center gap-2">
                          <span className="text-sm font-extrabold text-slate-950 dark:text-white">
                            {t(tweak.name)}
                          </span>
                          <span className={riskBadgeClass(tweak.risk)}>{riskLabel(tweak.risk)}</span>
                          {tweak.requires_admin && (
                            <span className="badge-warning">
                              <Lock className="h-3 w-3" />
                              {t('Administrateur')}
                            </span>
                          )}
                          {tweak.reversible && <span className="badge-success">{t('Réversible')}</span>}
                        </div>
                        <p className="mt-1 text-xs leading-5 text-slate-600 dark:text-slate-400">
                          {t(tweak.description)}
                        </p>
                        {tweak.restart_required && (
                          <p className="mt-1 text-[11px] font-semibold text-slate-500">
                            {t('Prise en compte après :')}{' '}{t(tweak.restart_required)}
                          </p>
                        )}
                      </div>
                      <button
                        onClick={() => handleTweakToggle(tweak)}
                        disabled={locked || busyId !== null}
                        className={tweak.enabled ? 'btn-accent shrink-0 text-xs' : 'btn-secondary shrink-0 text-xs'}
                        type="button"
                        aria-pressed={tweak.enabled}
                      >
                        {busyId === tweak.id ? '…' : tweak.enabled ? t('Activé') : t('Désactivé')}
                      </button>
                    </div>
                  )
                })}
              </div>
            </div>
          ))}
        </div>
      )}

      {!isLoading && activeTab === 'services' && (
        <div className="surface-strong p-5">
          {filtered.services.length === 0 && (
            <p className="mt-3 text-sm font-semibold text-slate-500">{t('Aucun service correspondant.')}</p>
          )}
          <div className="mt-4 space-y-2">
            {filtered.services.map(service => (
              <div
                key={service.name}
                className="rounded-lg border border-slate-200/70 p-3 dark:border-white/10"
              >
                <div className="flex flex-wrap items-start justify-between gap-3">
                  <div className="min-w-0 flex-1 basis-80">
                    <div className="flex flex-wrap items-center gap-2">
                      <span className="text-sm font-extrabold text-slate-950 dark:text-white">
                        {service.display_name || service.name}
                      </span>
                      {service.critical && (
                        <span className="badge-warning">
                          <Lock className="h-3 w-3" />
                          {t('Protégé')}
                        </span>
                      )}
                      <span className={service.state === 'Running' ? 'badge-success' : 'badge-neutral'}>
                        {valueLabel(service.state.toLowerCase())}
                      </span>
                      <span className="badge-neutral">
                        {valueLabel(service.start_mode)}
                      </span>
                    </div>
                    <p className="truncate font-mono text-[11px] text-slate-500">{service.name}</p>
                    {service.description && (
                      <p className="mt-1 line-clamp-2 text-xs leading-5 text-slate-600 dark:text-slate-400">
                        {service.description}
                      </p>
                    )}
                  </div>
                  <div className="flex shrink-0 flex-wrap gap-2">
                    <button
                      onClick={() =>
                        handleServiceStartMode(service, service.start_mode === 'auto' ? 'manual' : 'auto')
                      }
                      disabled={service.critical || busyId !== null}
                      className="btn-secondary text-xs"
                      type="button"
                    >
                      {service.start_mode === 'auto' ? t('Passer en manuel') : t('Passer en automatique')}
                    </button>
                    {service.state === 'Running' ? (
                      <button
                        onClick={() => handleServiceStop(service)}
                        disabled={service.critical || busyId !== null}
                        className="btn-secondary text-xs"
                        type="button"
                      >
                        <Square className="h-3.5 w-3.5" />
                        {t('Arrêter')}
                      </button>
                    ) : (
                      <button
                        onClick={() => handleServiceStart(service)}
                        disabled={service.critical || busyId !== null}
                        className="btn-secondary text-xs"
                        type="button"
                      >
                        <Play className="h-3.5 w-3.5" />
                        {t('Démarrer')}
                      </button>
                    )}
                  </div>
                </div>
              </div>
            ))}
          </div>
        </div>
      )}

      {!isLoading && activeTab === 'apps' && (
        <div className="surface-strong p-5">
          {filtered.apps.length === 0 && (
            <p className="text-sm font-semibold text-slate-500">{t('Aucune application correspondante.')}</p>
          )}
          <div className="space-y-2">
            {filtered.apps.map(app => (
              <div
                key={app.package_full_name}
                className="flex flex-wrap items-center justify-between gap-3 rounded-lg border border-slate-200/70 p-3 dark:border-white/10"
              >
                <div className="min-w-0 flex-1 basis-60">
                  <p className="truncate text-sm font-bold text-slate-900 dark:text-white">{app.name}</p>
                  <p className="truncate text-xs font-semibold text-slate-500">
                    {app.publisher} — {app.version}
                  </p>
                </div>
                {app.removable ? (
                  confirmPackage === app.package_full_name ? (
                    <div className="flex gap-2">
                      <button
                        onClick={() => handleRemovePackage(app)}
                        disabled={busyId !== null}
                        className="btn-primary text-xs"
                        type="button"
                      >
                        {t('Confirmer')}
                      </button>
                      <button onClick={() => setConfirmPackage(null)} className="btn-secondary text-xs" type="button">
                        {t('Annuler')}
                      </button>
                    </div>
                  ) : (
                    <button
                      onClick={() => setConfirmPackage(app.package_full_name)}
                      className="btn-secondary text-xs"
                      type="button"
                    >
                      {t('Supprimer')}
                    </button>
                  )
                ) : (
                  <span className="badge-neutral">{t('Composant système')}</span>
                )}
              </div>
            ))}
          </div>
        </div>
      )}

      {!isLoading && activeTab === 'startup' && (
        <div className="surface-strong p-5">
          {filtered.startup.length === 0 && (
            <p className="text-sm font-semibold text-slate-500">{t('Aucune entrée de démarrage.')}</p>
          )}
          <div className="space-y-2">
            {filtered.startup.map(entry => (
              <div
                key={entry.id}
                className="flex flex-wrap items-center justify-between gap-3 rounded-lg border border-slate-200/70 p-3 dark:border-white/10"
              >
                <div className="min-w-0 flex-1 basis-60">
                  <div className="flex flex-wrap items-center gap-2">
                    <p className="truncate text-sm font-bold text-slate-900 dark:text-white">{entry.name}</p>
                    {entry.invalid && (
                      <span className="badge-error">
                        <AlertTriangle className="h-3 w-3" />
                        {t('Entrée invalide')}
                      </span>
                    )}
                  </div>
                  <p className="truncate font-mono text-[11px] text-slate-500">{entry.command}</p>
                  <p className="text-[11px] font-semibold text-slate-500">
                    {entry.location} — {entry.scope}
                    {entry.publisher ? ` — ${entry.publisher}` : ''}
                    {entry.signature_status && entry.signature_status !== 'inconnu'
                      ? t(' (signature : {signature_status})', { signature_status: entry.signature_status })
                      : ''}
                  </p>
                  {!entry.target_exists && entry.target_path && (
                    <p className="text-[11px] font-semibold text-rose-600 dark:text-error">
                      {t('Cible introuvable :')}{' '}{entry.target_path}
                    </p>
                  )}
                </div>
                <button
                  onClick={() => handleStartupToggle(entry)}
                  disabled={busyId !== null}
                  className={entry.enabled ? 'btn-accent text-xs' : 'btn-secondary text-xs'}
                  type="button"
                >
                  {entry.enabled ? t('Activé') : t('Désactivé')}
                </button>
              </div>
            ))}
          </div>
        </div>
      )}

      {!isLoading && activeTab === 'tasks' && (
        <div className="surface-strong p-5">
          {filtered.tasks.length === 0 && (
            <p className="text-sm font-semibold text-slate-500">{t('Aucune tâche planifiée.')}</p>
          )}
          <div className="space-y-2">
            {filtered.tasks.map(task => (
              <div
                key={task.id}
                className="flex flex-wrap items-center justify-between gap-3 rounded-lg border border-slate-200/70 p-3 dark:border-white/10"
              >
                <div className="min-w-0 flex-1 basis-60">
                  <p className="truncate text-sm font-bold text-slate-900 dark:text-white">
                    {task.task_name}
                  </p>
                  {task.task_path !== '\\' && <p className="truncate font-mono text-[11px] text-slate-500">{task.task_path}</p>}
                  <p className="text-[11px] font-semibold text-slate-500">{valueLabel(task.state.toLowerCase())}{task.runs_at_startup ? ` — ${t('au démarrage ou à l’ouverture de session')}` : ''}{task.action ? ` — ${task.action}` : ''}</p>
                </div>
                <button
                  onClick={() => handleTaskToggle(task)}
                  disabled={busyId !== null}
                  className={task.enabled ? 'btn-accent text-xs' : 'btn-secondary text-xs'}
                  type="button"
                >
                  {task.enabled ? t('Activée') : t('Désactivée')}
                </button>
              </div>
            ))}
          </div>
        </div>
      )}

    </div>
  )
}
