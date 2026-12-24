import { useEffect, useRef, useState, type FormEvent } from 'react'
import { Code2, Database, Languages, RefreshCw, Settings, ShieldCheck, SlidersHorizontal, Wrench } from 'lucide-react'
import { invoke } from '@tauri-apps/api/core'
import { CartItem, UpgradeResult, WinGetSource } from '../types'
import { showToast } from './ToastContainer'
import { errorText, getLang, isSystemLang, setLang, t, type Lang } from '../i18n'

export default function SettingsView({ onUpgradeBatch, hasActiveOperations }: { onUpgradeBatch: (items: CartItem[], force: boolean) => Promise<unknown>; hasActiveOperations: boolean }) {
  const [sources, setSources] = useState<WinGetSource[]>([])
  const [loadingSources, setLoadingSources] = useState(false)
  const [installMode, setInstallMode] = useState<'silent' | 'interactive'>('silent')
  const [customCatalogUrl, setCustomCatalogUrl] = useState('')
  const [includeUnknown, setIncludeUnknown] = useState(true)
  const [forceUpgrade, setForceUpgrade] = useState(false)
  const [busyAction, setBusyAction] = useState<string | null>(null)
  const busyRef = useRef(false)

  const runMutation = async (label: string, action: () => Promise<void>) => {
    if (busyRef.current) return
    busyRef.current = true
    setBusyAction(label)
    try {
      await action()
    } catch (error) {
      showToast(t('{label} a échoué : {error}', { label, error: errorText(error) }), 'error')
    } finally {
      busyRef.current = false
      setBusyAction(null)
    }
  }

  const fetchSources = async () => {
    setLoadingSources(true)
    try {
      const results = await invoke<WinGetSource[]>('list_winget_sources')
      setSources(results)
    } catch (e) {
      console.error(e)
      showToast(t('Impossible de lister les sources WinGet.'), 'error')
    } finally {
      setLoadingSources(false)
    }
  }

  const runMaintenanceProfile = async (profile: 'fast-upgrade' | 'full-maintenance' | 'repair-sources') => {
    let sourcesUpdated = false
    try {
      if (profile === 'repair-sources') {
        await invoke('run_winget_maintenance_profile', { profile })
        showToast(t('Sources WinGet réparées.'), 'success')
      } else {
        await invoke('update_winget_sources')
        sourcesUpdated = true
        const available = await invoke<UpgradeResult[]>('check_upgrades', { includeUnknown: true })
        const items = available.map(item => ({ id: item.id, name: item.name }))
        if (items.length > 0) {
          await onUpgradeBatch(items, profile === 'full-maintenance')
          showToast(t('{length} mise(s) à jour ajoutée(s) à la file.', { length: items.length }), 'info')
        } else {
          showToast(t('Tous les logiciels sont déjà à jour.'), 'success')
        }
      }
      await fetchSources()
    } catch (e) {
      console.error(e)
      showToast(`${sourcesUpdated ? t('Sources mises à jour, mais la suite a échoué') : t('Maintenance échouée')} : ${e}`, 'error')
      if (sourcesUpdated) await fetchSources()
    }
  }

  const updateSources = async () => {
    try {
      const msg = await invoke<string>('update_winget_sources')
      showToast(msg, 'success')
      await fetchSources()
    } catch (e) {
      console.error(e)
      showToast(t('Échec de la mise à jour des sources : {e}', { e: errorText(e) }), 'error')
    }
  }

  const removeSource = async (name: string) => {
    const ok = confirm(t('Supprimer la source \'{name}\' ?', { name }))
    if (!ok) return
    try {
      const msg = await invoke<string>('remove_winget_source', { name })
      showToast(msg, 'success')
      await fetchSources()
    } catch (e) {
      console.error(e)
      showToast(t('Échec de la suppression de la source : {e}', { e: errorText(e) }), 'error')
    }
  }

  const resetSources = async () => {
    try {
      const msg = await invoke<string>('reset_winget_sources')
      showToast(msg, 'success')
      await fetchSources()
    } catch (e) {
      console.error(e)
      showToast(t('Échec de la réinitialisation des sources : {e}', { e: errorText(e) }), 'error')
    }
  }

  const cleanupWingetCache = async () => {
    try {
      const msg = await invoke<string>('cleanup_winget_download_cache')
      showToast(msg, 'success')
    } catch (e) {
      console.error(e)
      showToast(t('Échec du nettoyage du cache : {e}', { e: errorText(e) }), 'error')
    }
  }

  const openDeliveryOptimization = async () => {
    try {
      const msg = await invoke<string>('open_delivery_optimization_settings')
      showToast(msg, 'info')
    } catch (e) {
      console.error(e)
      showToast(t('Échec de l\'ouverture des paramètres : {e}', { e: errorText(e) }), 'error')
    }
  }

  useEffect(() => {
    fetchSources()

    const savedMode = localStorage.getItem('neoget-install-mode')
    if (savedMode) setInstallMode(savedMode as 'silent' | 'interactive')

    const savedCatalog = localStorage.getItem('neoget-custom-catalog-url')
    if (savedCatalog) setCustomCatalogUrl(savedCatalog)

    const savedIncludeUnknown = localStorage.getItem('neoget-winget-include-unknown')
    if (savedIncludeUnknown !== null) setIncludeUnknown(savedIncludeUnknown === 'true')

    const savedForceUpgrade = localStorage.getItem('neoget-winget-force-upgrade')
    if (savedForceUpgrade !== null) setForceUpgrade(savedForceUpgrade === 'true')
  }, [])

  const handleSaveGeneral = (e: FormEvent) => {
    e.preventDefault()
    localStorage.setItem('neoget-install-mode', installMode)
    localStorage.setItem('neoget-winget-include-unknown', String(includeUnknown))
    localStorage.setItem('neoget-winget-force-upgrade', String(forceUpgrade))
    showToast(t('Paramètres généraux enregistrés.'), 'success')
  }

  const resetCatalog = () => {
    setCustomCatalogUrl('')
    localStorage.removeItem('neoget-custom-catalog-url')
    localStorage.removeItem('neoget-custom-software')
    showToast(t('Catalogue réinitialisé.'), 'info')
    window.dispatchEvent(new Event('catalog-updated'))
  }

  const handleSaveCatalogUrl = async (e: FormEvent) => {
    e.preventDefault()
    if (!customCatalogUrl) {
      resetCatalog()
      return
    }

    try {
      showToast(t('Téléchargement du catalogue externe...'), 'info')
      const response = await fetch(customCatalogUrl)
      if (!response.ok) throw new Error(`HTTP ${response.status}`)
      const data = await response.json()

      if (data && Array.isArray(data.categories)) {
        const list: any[] = []
        data.categories.forEach((cat: any) => {
          if (cat.software && Array.isArray(cat.software)) {
            cat.software.forEach((app: any) => {
              list.push({
                name: app.name,
                package: app.package || app.id,
                description: app.description,
                category: cat.name
              })
            })
          }
        })

        localStorage.setItem('neoget-custom-catalog-url', customCatalogUrl)
        localStorage.setItem('neoget-custom-software', JSON.stringify(list))
        showToast(t('Nouveau catalogue importé et synchronisé.'), 'success')
        window.dispatchEvent(new Event('catalog-updated'))
      } else {
        throw new Error(t('Structure JSON invalide : la clé \'categories\' est absente ou incorrecte.'))
      }
    } catch (e) {
      console.error(e)
      showToast(t('Échec du chargement : {e}', { e: errorText(e) }), 'error')
    }
  }

  return (
    <div className="space-y-5 pb-24">
      <div>
        <div className="flex flex-col gap-4 lg:flex-row lg:items-end lg:justify-between">
          <div>
            <h1 className="page-title">{t('Sources et paramètres')}</h1>
            <p className="page-copy mt-2">
              {t('Ajustez le mode d\'installation, la langue et les catalogues de logiciels.')}
            </p>
          </div>
          <div className="flex h-11 w-11 items-center justify-center rounded-lg border border-accent/20 bg-accent/10 text-accent">
            <SlidersHorizontal className="h-5 w-5" />
          </div>
        </div>
      </div>

      <div className="grid gap-5 xl:grid-cols-[minmax(0,1fr)_340px]">
        <section className="space-y-5">
          <div className="surface-strong p-5">
            <div className="flex items-center gap-3 border-b border-slate-200/70 pb-4 dark:border-white/10">
              <div className="flex h-10 w-10 items-center justify-center rounded-lg border border-primary/20 bg-primary/10 text-primary">
                <Settings className="h-5 w-5" />
              </div>
              <div>
                <h3 className="font-heading text-lg font-extrabold text-slate-950 dark:text-white">{t('Paramètres généraux')}</h3>
                <p className="text-sm font-medium text-slate-500">{t('Préférences locales conservées sur ce poste.')}</p>
              </div>
            </div>

            <form onSubmit={handleSaveGeneral} className="mt-5 space-y-5">
              <div className="grid gap-4 md:grid-cols-2">
                <label className="block">
                  <span className="mb-2 flex items-center gap-2 text-xs font-black uppercase tracking-[0.14em] text-slate-500">
                    <Languages className="h-3.5 w-3.5" />
                    {t('Langue')}
                  </span>
                  <select
                    className="input-field"
                    value={isSystemLang() ? 'system' : getLang()}
                    onChange={e => setLang(e.target.value === 'system' ? null : (e.target.value as Lang))}
                  >
                    <option value="system">{t('Langue de Windows')}</option>
                    <option value="fr">Français</option>
                    <option value="en">English</option>
                  </select>
                </label>

                <div>
                  <span className="mb-2 flex items-center gap-2 text-xs font-black uppercase tracking-[0.14em] text-slate-500">
                    <Wrench className="h-3.5 w-3.5" />
                    {t('Mode d\'exécution')}
                  </span>
                  <div className="grid grid-cols-2 gap-1 rounded-lg border border-slate-200 bg-slate-100 p-1 dark:border-white/10 dark:bg-white/[0.045]">
                    {[
                      ['silent', t('Silencieux')],
                      ['interactive', t('Interactif')]
                    ].map(([value, label]) => (
                      <button
                        key={value}
                        type="button"
                        onClick={() => setInstallMode(value as 'silent' | 'interactive')}
                        className={`rounded-md px-3 py-2 text-sm font-bold transition ${
                          installMode === value
                            ? 'bg-white text-slate-950 shadow-xs dark:bg-white dark:text-slate-950'
                            : 'text-slate-500 hover:text-slate-950 dark:hover:text-white'
                        }`}
                      >
                        {label}
                      </button>
                    ))}
                  </div>
                </div>
              </div>

              <div className="grid gap-3 md:grid-cols-2">
                <label className="flex items-center gap-2 rounded-lg border border-slate-200/70 bg-slate-50 px-3 py-2 text-sm font-semibold dark:border-white/10 dark:bg-white/[0.04]">
                  <input type="checkbox" checked={includeUnknown} onChange={e => setIncludeUnknown(e.target.checked)} />
                  {t('Inclure inconnus (`--include-unknown`)')}
                </label>
                <label className="flex items-center gap-2 rounded-lg border border-slate-200/70 bg-slate-50 px-3 py-2 text-sm font-semibold dark:border-white/10 dark:bg-white/[0.04]">
                  <input type="checkbox" checked={forceUpgrade} onChange={e => setForceUpgrade(e.target.checked)} />
                  {t('Forcer upgrades (`--force`)')}
                </label>
              </div>

              <button type="submit" className="btn-primary">
                {t('Enregistrer les paramètres')}
              </button>
            </form>
          </div>

          <div className="surface-strong p-5">
            <div className="flex items-center gap-3 border-b border-slate-200/70 pb-4 dark:border-white/10">
              <div className="flex h-10 w-10 items-center justify-center rounded-lg border border-accent/20 bg-accent/10 text-accent">
                <Code2 className="h-5 w-5" />
              </div>
              <div>
                <h3 className="font-heading text-lg font-extrabold text-slate-950 dark:text-white">{t('Catalogue externe')}</h3>
                <p className="text-sm font-medium text-slate-500">{t('Synchronisez une liste d\'applications personnalisée pour votre équipe.')}</p>
              </div>
            </div>

            <form onSubmit={handleSaveCatalogUrl} className="mt-5 space-y-4">
              <label className="block">
                <span className="mb-2 block text-xs font-black uppercase tracking-[0.14em] text-slate-500">{t('URL JSON')}</span>
                <input
                  type="url"
                  placeholder="https://votre-site.com/catalogue-perso.json"
                  value={customCatalogUrl}
                  onChange={e => setCustomCatalogUrl(e.target.value)}
                  className="input-field"
                />
              </label>

              <div className="flex flex-wrap gap-2">
                <button type="submit" className="btn-accent">
                  {t('Télécharger et synchroniser')}
                </button>
                {customCatalogUrl && (
                  <button type="button" onClick={resetCatalog} className="btn-secondary">
                    {t('Réinitialiser')}
                  </button>
                )}
              </div>
            </form>
          </div>

          <div className="surface-strong p-5">
            <div className="flex items-center gap-3 border-b border-slate-200/70 pb-4 dark:border-white/10">
              <div className="flex h-10 w-10 items-center justify-center rounded-lg border border-primary/20 bg-primary/10 text-primary">
                <Wrench className="h-5 w-5" />
              </div>
              <div>
                <h3 className="font-heading text-lg font-extrabold text-slate-950 dark:text-white">{t('Maintenance WinGet')}</h3>
                <p className="text-sm font-medium text-slate-500">{t('Profils rapides pour sources et upgrades globaux.')}</p>
              </div>
            </div>
            <div className="mt-5 flex flex-wrap gap-2">
              <button type="button" className="btn-secondary" disabled={Boolean(busyAction) || hasActiveOperations} onClick={() => runMutation(t('Mise à jour des sources'), updateSources)}>
                winget source update
              </button>
              <button type="button" className="btn-secondary" disabled={Boolean(busyAction) || hasActiveOperations} onClick={() => runMutation(t('Réinitialisation des sources'), resetSources)}>
                winget source reset --force
              </button>
              <button type="button" className="btn-accent" disabled={Boolean(busyAction) || hasActiveOperations} onClick={() => runMutation(t('Upgrade rapide'), () => runMaintenanceProfile('fast-upgrade'))}>
                {t('Upgrade rapide')}
              </button>
              <button type="button" className="btn-secondary" disabled={Boolean(busyAction) || hasActiveOperations} onClick={() => runMutation(t('Réparation des sources'), () => runMaintenanceProfile('repair-sources'))}>
                {t('Réparer les sources')}
              </button>
              <button type="button" className="btn-secondary" disabled={Boolean(busyAction) || hasActiveOperations} onClick={() => runMutation(t('Maintenance forcée'), () => runMaintenanceProfile('full-maintenance'))}>
                {t('Mode maintenance forcée')}
              </button>
              <button type="button" className="btn-secondary" disabled={Boolean(busyAction) || hasActiveOperations} onClick={() => runMutation(t('Nettoyage du cache'), cleanupWingetCache)}>
                {t('Nettoyer cache winget')}
              </button>
              <button type="button" className="btn-secondary" onClick={openDeliveryOptimization}>
                {t('Ouvrir Delivery Optimization')}
              </button>
            </div>
            {busyAction && <p className="mt-3 text-sm text-slate-500" role="status">{busyAction}{' '}{t('en cours…')}</p>}
            {hasActiveOperations && <p className="mt-3 text-sm text-slate-500" role="status">{t('Terminez la file d\'opérations avant la maintenance.')}</p>}
          </div>
        </section>

        <aside className="space-y-5">
          <div className="surface-strong p-5">
            <div className="flex items-center justify-between gap-3 border-b border-slate-200/70 pb-4 dark:border-white/10">
              <div className="flex items-center gap-3">
                <div className="flex h-10 w-10 items-center justify-center rounded-lg border border-primary/20 bg-primary/10 text-primary">
                  <Database className="h-5 w-5" />
                </div>
                <div>
                  <h3 className="font-heading text-base font-extrabold text-slate-950 dark:text-white">{t('Dépôts actifs')}</h3>
                  <p className="text-xs font-semibold text-slate-500">{sources.length}{' '}{t('source(s) WinGet')}</p>
                </div>
              </div>
              <button onClick={fetchSources} disabled={loadingSources} className="icon-button" type="button" title={t('Actualiser les sources')}>
                <RefreshCw className={`h-4 w-4 ${loadingSources ? 'animate-spin' : ''}`} />
              </button>
            </div>

            <div className="mt-4 space-y-2">
              {loadingSources ? (
                <div className="space-y-2">
                  <div className="skeleton-line h-14" />
                  <div className="skeleton-line h-14" />
                </div>
              ) : sources.length > 0 ? (
                sources.map((src, idx) => (
                  <div key={`${src.name}-${idx}`} className="rounded-lg border border-slate-200/70 bg-slate-50 p-3 dark:border-white/10 dark:bg-white/[0.04]">
                    <div className="flex items-start gap-2">
                      <ShieldCheck className="mt-0.5 h-4 w-4 shrink-0 text-success" />
                      <div className="min-w-0">
                        <h4 className="truncate text-sm font-extrabold text-slate-950 dark:text-white">{src.name}</h4>
                        <code className="mt-1 block break-all text-[11px] font-semibold text-slate-500">{src.argument}</code>
                        {src.name.toLowerCase() === 'msstore' && (
                          <button
                            type="button"
                            onClick={() => runMutation(t('Suppression de {name}', { name: src.name }), () => removeSource(src.name))}
                            disabled={Boolean(busyAction) || hasActiveOperations}
                            className="mt-2 rounded-md border border-warning/30 bg-warning/10 px-2 py-1 text-[11px] font-bold text-warning"
                          >
                            {t('Retirer msstore')}
                          </button>
                        )}
                      </div>
                    </div>
                  </div>
                ))
              ) : (
                <p className="rounded-lg border border-dashed border-slate-300 p-4 text-center text-sm font-medium text-slate-500 dark:border-white/10">
                  {t('Aucun dépôt actif détecté.')}
                </p>
              )}
            </div>
          </div>

          <div className="surface-strong p-5">
            <div className="flex items-center gap-3 border-b border-slate-200/70 pb-4 dark:border-white/10">
              <div className="flex h-10 w-10 items-center justify-center rounded-lg border border-accent/20 bg-accent/10 text-accent">
                <Code2 className="h-5 w-5" />
              </div>
              <div>
                <h3 className="font-heading text-base font-extrabold text-slate-950 dark:text-white">{t('À propos')}</h3>
                <p className="text-xs font-semibold text-slate-500">{`NeoGet ${__APP_VERSION__}`}</p>
              </div>
            </div>
            <div className="mt-4 space-y-2 text-xs">
              <div className="flex justify-between rounded-lg border border-slate-200/70 bg-slate-50 p-2.5 dark:border-white/10 dark:bg-white/[0.04]">
                <span className="font-bold text-slate-500">{t('Application')}</span>
                <span className="font-extrabold text-slate-950 dark:text-white">NeoGet</span>
              </div>
              <div className="flex justify-between rounded-lg border border-slate-200/70 bg-slate-50 p-2.5 dark:border-white/10 dark:bg-white/[0.04]">
                <span className="font-bold text-slate-500">{t('Version')}</span>
                <span className="font-extrabold text-accent font-mono">{__APP_VERSION__}</span>
              </div>
              <div className="flex justify-between rounded-lg border border-slate-200/70 bg-slate-50 p-2.5 dark:border-white/10 dark:bg-white/[0.04]">
                <span className="font-bold text-slate-500">{t('Moteur')}</span>
                <span className="font-extrabold text-slate-950 dark:text-white">Tauri 2 + React 19</span>
              </div>
              <div className="flex justify-between rounded-lg border border-slate-200/70 bg-slate-50 p-2.5 dark:border-white/10 dark:bg-white/[0.04]">
                <span className="font-bold text-slate-500">{t('Licence')}</span>
                <span className="font-extrabold text-slate-950 dark:text-white">{t('Tous droits réservés')}</span>
              </div>
            </div>
          </div>
        </aside>
      </div>
    </div>
  )
}
