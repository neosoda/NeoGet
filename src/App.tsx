import { lazy, Suspense, useEffect, useMemo, useState } from 'react'
import { motion, AnimatePresence } from 'framer-motion'
import { AlertCircle, CheckCircle2, Minimize2, X } from 'lucide-react'
import { invoke } from '@tauri-apps/api/core'
import Header from './components/Header'
import Sidebar from './components/Sidebar'
import CartDrawer from './components/CartDrawer'
import ErrorBoundary from './components/ErrorBoundary'
import CommandPalette from './components/CommandPalette'
import DashboardView from './components/DashboardView'
import ToastContainer, { showToast } from './components/ToastContainer'
import { errorText, t, useLang } from './i18n'
import { sectionOf, type ViewId } from './navigation'
import { Loading } from './components/ui'
import { openAdminTool } from './utils/adminTools'
import { useTheme } from './hooks/useTheme'
import { useSystemStatus } from './hooks/useSystemStatus'
import { useCart } from './hooks/useCart'
import { useInstallation } from './hooks/useInstallation'

// Chaque page est chargée à sa première ouverture.
const UpgradesView = lazy(() => import('./components/UpgradesView'))
const InstalledView = lazy(() => import('./components/InstalledView'))
const SettingsView = lazy(() => import('./components/SettingsView'))
const WindowsToolkitView = lazy(() => import('./components/WindowsToolkitView'))
const CleanupView = lazy(() => import('./components/CleanupView'))
const StorageView = lazy(() => import('./components/StorageView'))
const HistoryView = lazy(() => import('./components/HistoryView'))
const InventoryView = lazy(() => import('./components/InventoryView'))
const PerformanceView = lazy(() => import('./components/PerformanceView'))
const PowerView = lazy(() => import('./components/PowerView'))
const NetworkToolsView = lazy(() => import('./components/NetworkToolsView'))
const RepairView = lazy(() => import('./components/RepairView'))
const ReportsView = lazy(() => import('./components/ReportsView'))
const SoftwareGrid = lazy(() => import('./components/SoftwareGrid'))
const AdminToolsView = lazy(() => import('./components/AdminToolsView'))

function App() {
  const { darkMode, toggleTheme } = useTheme()
  // Un changement de langue redessine toute l'application.
  useLang()
  const { isAdmin, wingetInstalled, checkWinget } = useSystemStatus()
  const { cart, handleAddToCart, handleRemoveFromCart, handleClearCart, setCart } = useCart()

  const {
    installing,
    batchStatus,
    loading,
    operations,
    handleInstallSoftware,
    handleInstallBatch,
    handleUpgradeSoftware: queueUpgradeSoftware,
    handleUpgradeBatch,
    handleUninstallSoftware: queueUninstallSoftware,
    closeOverlay
  } = useInstallation(handleClearCart)

  const [view, setView] = useState<ViewId>('dashboard')
  const [repairFocus, setRepairFocus] = useState<string | null>(null)
  const [isMinimized, setIsMinimized] = useState(false)
  const [isPaletteOpen, setIsPaletteOpen] = useState(false)

  useEffect(() => {
    if (installing) setIsMinimized(false)
  }, [installing])

  useEffect(() => {
    if (batchStatus && batchStatus.is_finished && !batchStatus.error && batchStatus.total > 0) {
      showToast(t('Toutes les opérations ont réussi.'), 'success')
    }

    if (batchStatus && batchStatus.is_finished && batchStatus.error) {
      showToast(t('Opérations terminées avec des erreurs.'), 'error')
    }
  }, [batchStatus])

  const handleExport = async () => {
    if (cart.length === 0) {
      showToast(t('Votre panier est vide. Ajoutez d\'abord des logiciels à exporter.'), 'error')
      return
    }
    try {
      const msg = await invoke<string>('export_configuration', { items: cart })
      showToast(msg, 'success')
    } catch (e) {
      console.error(e)
      showToast(t('Erreur d\'exportation : {e}', { e: errorText(e) }), 'error')
    }
  }

  const handleImport = async () => {
    try {
      const items = await invoke<any[]>('import_configuration')
      if (items && items.length > 0) {
        setCart(items)
        showToast(t('{length} logiciel(s) importé(s) avec succès.', { length: items.length }), 'success')
      }
    } catch (e) {
      console.error(e)
      if (String(e) !== 'Import annulé') {
        showToast(t('Erreur d\'importation : {e}', { e: errorText(e) }), 'error')
      }
    }
  }

  useEffect(() => {
    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'k' && (e.ctrlKey || e.metaKey)) {
        e.preventDefault()
        setIsPaletteOpen(prev => !prev)
      }
    }
    window.addEventListener('keydown', handleKeyDown)
    return () => window.removeEventListener('keydown', handleKeyDown)
  }, [])

  const navigate = (next: ViewId) => {
    setRepairFocus(null)
    setView(next)
  }

  const openRepair = (id: string) => {
    setRepairFocus(id)
    setView('repair')
  }

  const paletteActions: Record<string, () => void> = {
    export: () => void handleExport(),
    import: () => void handleImport(),
    clear: () => {
      handleClearCart()
      showToast(t('Le panier a été vidé.'), 'info')
    },
    theme: toggleTheme,
    fix: () => openRepair('winget_sources')
  }

  const handleUpgradeSoftware = async (id: string, name: string) => {
    try {
      await queueUpgradeSoftware(id, name)
    } catch (e) {
      showToast(t('Impossible de planifier {name} : {e}', { name, e: errorText(e) }), 'error')
    }
  }

  const handleInstall = async (id: string, name: string) => {
    try {
      await handleInstallSoftware(id, name)
    } catch (e) {
      showToast(t('Impossible de planifier {name} : {e}', { name, e: errorText(e) }), 'error')
    }
  }

  const handleCartInstall = async () => {
    try {
      await handleInstallBatch(cart)
    } catch (e) {
      showToast(t('Impossible de planifier le panier : {e}', { e: errorText(e) }), 'error')
    }
  }

  const handleUninstallSoftware = async (id: string, name: string) => {
    try {
      await queueUninstallSoftware(id, name)
    } catch (e) {
      showToast(t('Impossible de planifier {name} : {e}', { name, e: errorText(e) }), 'error')
    }
  }

  const handlePaletteAddToCart = (id: string, name: string) => {
    handleAddToCart({ id, name })
    showToast(t('{name} ajouté au panier.', { name }), 'success')
  }

  const progress = Math.round(batchStatus?.progress_percent ?? 0)
  const section = useMemo(() => sectionOf(view), [view])
  const toolkitTab = view === 'tweaks' || view === 'services' || view === 'apps' || view === 'startup' || view === 'tasks' ? view : null

  return (
    <div className="relative flex h-screen overflow-hidden bg-light-bg text-slate-900 dark:bg-dark-bg dark:text-slate-100">
      <CommandPalette
        isOpen={isPaletteOpen}
        onClose={() => setIsPaletteOpen(false)}
        onAction={key => paletteActions[key]?.()}
        onNavigate={navigate}
        onAddToCart={handlePaletteAddToCart}
      />
      <Sidebar active={section.id} onNavigate={navigate} isAdmin={isAdmin} />
      <div className="flex min-w-0 flex-1 flex-col overflow-hidden">
        <Header
          section={section}
          view={view}
          onNavigate={navigate}
          darkMode={darkMode}
          onToggleTheme={toggleTheme}
          onOpenCommand={() => setIsPaletteOpen(true)}
          cartActions={section.id === 'software' ? { onExport: handleExport, onImport: handleImport } : undefined}
        />
        <main key={view} className="flex-1 overflow-y-auto px-4 py-6 sm:px-6 lg:px-8">
          <div className="mx-auto max-w-[1500px]">
            <ErrorBoundary>
              <Suspense fallback={<Loading label={t('Chargement…')} />}>
              {section.id === 'software' && wingetInstalled === false && <WingetMissing onInstalled={checkWinget} />}
              {view === 'dashboard' && <DashboardView isAdmin={isAdmin} onNavigate={navigate} onRepair={openRepair} />}
              {(view === 'starter' || view === 'search') && (
                <SoftwareGrid
                  darkMode={darkMode}
                  cart={cart}
                  onAddToCart={handleAddToCart}
                  onRemoveFromCart={handleRemoveFromCart}
                  onInstall={handleInstall}
                  loading={loading}
                  mode={view === 'starter' ? 'starter' : 'global'}
                />
              )}
              {view === 'updates' && <UpgradesView loading={loading} onUpgrade={handleUpgradeSoftware} onUpgradeBatch={handleUpgradeBatch} />}
              {view === 'installed' && <InstalledView onUninstall={handleUninstallSoftware} activePackages={loading} />}
              {(view === 'hardware' || view === 'disks' || view === 'adapters' || view === 'connections' || view === 'security' || view === 'accounts' || view === 'events') && (
                <InventoryView key={view} id={view} isAdmin={isAdmin} />
              )}
              {view === 'drivers' && (
                <InventoryView id="drivers" isAdmin={isAdmin}>
                  <ToolLink tool="device_manager" />
                </InventoryView>
              )}
              {view === 'windows_update' && (
                <InventoryView id="windows_update" isAdmin={isAdmin}>
                  <ToolLink tool="windows_update" />
                </InventoryView>
              )}
              {view === 'storage' && <StorageView />}
              {view === 'network_tools' && <NetworkToolsView />}
              {view === 'processes' && <PerformanceView isAdmin={isAdmin} />}
              {view === 'power' && <PowerView isAdmin={isAdmin} />}
              {toolkitTab && <WindowsToolkitView activeTab={toolkitTab} isAdmin={isAdmin} onOpenHistory={() => navigate('history')} />}
              {view === 'cleanup' && <CleanupView isAdmin={isAdmin} />}
              {view === 'repair' && <RepairView isAdmin={isAdmin} focus={repairFocus} />}
              {view === 'admin_tools' && <AdminToolsView />}
              {view === 'reports' && <ReportsView isAdmin={isAdmin} />}
              {view === 'history' && <HistoryView />}
              {view === 'settings' && <SettingsView onUpgradeBatch={handleUpgradeBatch} hasActiveOperations={loading.size > 0} />}
              </Suspense>
            </ErrorBoundary>
          </div>
        </main>
      </div>

      <ToastContainer />

      <AnimatePresence>
        {cart.length > 0 && !installing && (
          <CartDrawer
            items={cart}
            onRemove={handleRemoveFromCart}
            onClear={handleClearCart}
            onInstall={handleCartInstall}
          />
        )}
      </AnimatePresence>

      <AnimatePresence>
        {installing && isMinimized && batchStatus && (
          <motion.button
            initial={{ scale: 0.92, opacity: 0, y: 24 }}
            animate={{ scale: 1, opacity: 1, y: 0 }}
            exit={{ scale: 0.92, opacity: 0, y: 24 }}
            onClick={() => setIsMinimized(false)}
            className="fixed bottom-5 right-5 z-[999] flex items-center gap-3 rounded-lg border border-accent/25 bg-[#0E171D]/[0.92] px-4 py-3 text-sm font-bold text-white shadow-soft-dark backdrop-blur-xl transition hover:border-accent/40"
            type="button"
          >
            {batchStatus.is_finished ? batchStatus.error ? <AlertCircle className="h-4 w-4 text-error" /> : <CheckCircle2 className="h-4 w-4 text-success" /> : <span className="h-4 w-4 animate-spin rounded-full border-2 border-accent border-t-transparent" />}
            <span className="max-w-[220px] truncate">{batchStatus.is_finished ? t('Opérations terminées') : batchStatus.current_name || t('Opération...')}</span>
            <span className="text-accent">{progress}%</span>
          </motion.button>
        )}
      </AnimatePresence>

      <AnimatePresence>
        {installing && !isMinimized && batchStatus && (
          <>
            <motion.div
              initial={{ opacity: 0 }}
              animate={{ opacity: 0.62 }}
              exit={{ opacity: 0 }}
              onClick={() => setIsMinimized(true)}
              className="fixed inset-0 z-[1000] bg-black backdrop-blur-xs"
            />
            <motion.aside
              initial={{ x: '100%' }}
              animate={{ x: 0 }}
              exit={{ x: '100%' }}
              transition={{ type: 'spring', damping: 28, stiffness: 220 }}
              className="fixed bottom-0 right-0 top-0 z-[1001] flex w-full max-w-md flex-col border-l border-white/10 bg-[#091116]/[0.96] p-5 text-white shadow-soft-dark backdrop-blur-2xl"
            >
              <div className="mb-6 flex items-start justify-between gap-4 border-b border-white/10 pb-4">
                <div>
                  <div className="flex items-center gap-2 text-xs font-bold uppercase tracking-[0.16em] text-accent">
                    {t('File d\'attente')}
                  </div>
                  <h3 className="mt-2 font-heading text-2xl font-extrabold">{t('Suivi d\'installation')}</h3>
                  <p className="mt-1 text-sm text-slate-400">{t('Opérations terminées sur le total demandé.')}</p>
                </div>
                <div className="flex gap-2">
                  <button
                    onClick={() => setIsMinimized(true)}
                    className="icon-button border-white/10 bg-white/[0.055] text-slate-400 hover:bg-white/[0.09] hover:text-white"
                    title={t('Minimiser')}
                    type="button"
                  >
                    <Minimize2 className="h-4 w-4" />
                  </button>
                  {batchStatus.is_finished && (
                    <button
                      onClick={closeOverlay}
                      className="icon-button border-white/10 bg-white/[0.055] text-slate-400 hover:bg-white/[0.09] hover:text-white"
                      title={t('Fermer')}
                      type="button"
                    >
                      <X className="h-4 w-4" />
                    </button>
                  )}
                </div>
              </div>

              <div className="flex-1 space-y-5 overflow-y-auto pr-1">
                <div className="space-y-2" aria-live="polite">
                  {operations.map(operation => (
                    <div key={operation.id} className="rounded-lg border border-white/10 bg-white/[0.045] p-3 text-sm">
                      <div className="flex items-center justify-between gap-3">
                        <span className="font-bold">{operation.packageName}</span>
                        <span className={operation.status === 'failed' ? 'text-error' : operation.status === 'success' ? 'text-success' : 'text-accent'}>
                          {{ queued: t('En attente'), running: t('En cours'), success: t('Terminé'), failed: t('Échec'), cancelled: t('Annulé') }[operation.status]}
                        </span>
                      </div>
                      {operation.error && <p className="mt-1 whitespace-pre-wrap text-xs text-rose-200">{operation.error}</p>}
                    </div>
                  ))}
                </div>
                <div className="surface-soft border-white/10 bg-white/[0.045] p-4">
                  <div className="flex items-center gap-4">
                    {!batchStatus.is_finished ? (
                      <div className="relative flex h-14 w-14 shrink-0 items-center justify-center">
                        <span className="absolute inset-0 rounded-full border-4 border-white/10" />
                        <span className="absolute inset-0 animate-spin rounded-full border-4 border-accent border-t-transparent" />
                        <span className="text-xs font-extrabold text-accent">{progress}%</span>
                      </div>
                    ) : (
                      <div className={`flex h-14 w-14 shrink-0 items-center justify-center rounded-lg border ${batchStatus.error ? 'border-error/20 bg-error/10 text-error' : 'border-success/20 bg-success/10 text-success'}`}>
                        {batchStatus.error ? <AlertCircle className="h-7 w-7" /> : <CheckCircle2 className="h-7 w-7" />}
                      </div>
                    )}
                    <div className="min-w-0">
                      <h4 className="truncate text-base font-extrabold text-white">
                        {batchStatus.current_name || t('Initialisation...')}
                      </h4>
                      <p className="mt-1 text-sm leading-5 text-slate-400">{batchStatus.message}</p>
                    </div>
                  </div>

                  <div className="mt-5 space-y-2">
                    <div className="h-2 overflow-hidden rounded-full bg-white/10">
                      <motion.div
                        initial={{ width: '0%' }}
                        animate={{ width: `${progress}%` }}
                        className="h-full rounded-full bg-accent"
                      />
                    </div>
                    <div className="flex justify-between text-[11px] font-bold uppercase tracking-[0.14em] text-slate-500">
                      <span>{t('Progression')}</span>
                      <span>{batchStatus.current_index} / {batchStatus.total}</span>
                    </div>
                  </div>
                </div>

                {batchStatus.error && (
                  <div className="rounded-lg border border-error/25 bg-error/10 p-4 text-error">
                    <div className="flex gap-3">
                      <AlertCircle className="mt-0.5 h-4 w-4 shrink-0" />
                      <div>
                        <p className="text-sm font-bold">{t('Erreur signalée')}</p>
                        <p className="mt-1 text-sm leading-5 text-rose-200">{batchStatus.error}</p>
                      </div>
                    </div>
                  </div>
                )}
              </div>

              {batchStatus.is_finished && (
                <button onClick={closeOverlay} className="btn-accent mt-5 w-full py-3" type="button">
                  {t('Fermer la file d\'attente')}
                </button>
              )}
            </motion.aside>
          </>
        )}
      </AnimatePresence>
    </div>
  )
}

function ToolLink({ tool }: { tool: string }) {
  return (
    <button onClick={() => openAdminTool(tool)} className="btn-secondary" type="button">
      {tool === 'windows_update' ? t('Ouvrir Windows Update') : t('Ouvrir le Gestionnaire de périphériques')}
    </button>
  )
}

function WingetMissing({ onInstalled }: { onInstalled: () => Promise<void> }) {
  const [busy, setBusy] = useState(false)
  const install = async () => {
    setBusy(true)
    try {
      await invoke('install_winget')
      showToast(t('WinGet est installé.'), 'success')
      await onInstalled()
    } catch (e) {
      showToast(errorText(e), 'error')
    } finally {
      setBusy(false)
    }
  }
  return (
    <div className="mb-5 flex flex-wrap items-center justify-between gap-3 rounded-lg border border-warning/40 bg-warning/10 p-4 text-sm" role="alert">
      <p>{t('WinGet est absent de ce poste : aucune opération logicielle n\'est possible sans lui.')}</p>
      <button onClick={install} disabled={busy} className="btn-primary" type="button">
        {busy ? t('Téléchargement et vérification de la signature…') : t('Installer WinGet depuis Microsoft')}
      </button>
    </div>
  )
}

export default App
