import { useCallback, useEffect, useState } from 'react'
import { AlertTriangle, History, RefreshCw, RotateCcw, ShieldCheck, Trash2 } from 'lucide-react'
import { invoke } from '@tauri-apps/api/core'
import type { BackupEntry, CleanupReceipt } from '../types'
import { formatBytes, formatDate } from '../utils/format'
import { showToast } from './ToastContainer'
import { errorText, t } from '../i18n'

export default function HistoryView() {
  const [receipts, setReceipts] = useState<CleanupReceipt[]>([])
  const [backups, setBackups] = useState<BackupEntry[]>([])
  const [loading, setLoading] = useState(false)
  const [busyId, setBusyId] = useState<string | null>(null)
  const [expanded, setExpanded] = useState<string | null>(null)

  const load = useCallback(async () => {
    setLoading(true)
    try {
      const [receiptList, backupList] = await Promise.all([
        invoke<CleanupReceipt[]>('cleanup_history'),
        invoke<BackupEntry[]>('backup_list')
      ])
      setReceipts(receiptList)
      setBackups(backupList)
    } catch (e) {
      console.error(e)
      showToast(t('Lecture de l\'historique impossible : {e}', { e: errorText(e) }), 'error')
    } finally {
      setLoading(false)
    }
  }, [])

  useEffect(() => {
    void load()
  }, [load])

  const handleRestore = async (id: string) => {
    setBusyId(id)
    try {
      const message = await invoke<string>('backup_restore', { id })
      showToast(message, 'success')
      await load()
    } catch (e) {
      console.error(e)
      showToast(t('Restauration refusée : {e}', { e: errorText(e) }), 'error')
    } finally {
      setBusyId(null)
    }
  }

  const handleRestoreAll = async () => {
    const pending = backups.filter(entry => entry.restorable && !entry.restored_at).map(entry => entry.id)
    if (pending.length === 0) {
      showToast(t('Aucune sauvegarde à restaurer.'), 'info')
      return
    }
    setBusyId('all')
    try {
      const messages = await invoke<string[]>('backup_restore_many', { ids: pending })
      showToast(t('{length} sauvegarde(s) restaurée(s).', { length: messages.length }), 'success')
      await load()
    } catch (e) {
      console.error(e)
      showToast(t('Restauration groupée incomplète : {e}', { e: errorText(e) }), 'error')
      await load()
    } finally {
      setBusyId(null)
    }
  }

  const handleDelete = async (id: string) => {
    setBusyId(id)
    try {
      await invoke('backup_delete', { id })
      showToast(t('Sauvegarde retirée de l’historique.'), 'info')
      await load()
    } catch (e) {
      showToast(t('Suppression impossible : {e}', { e: errorText(e) }), 'error')
    } finally {
      setBusyId(null)
    }
  }

  const handleRestorePoint = async () => {
    setBusyId('restore-point')
    try {
      const message = await invoke<string>('create_restore_point', {
        description: 'NeoGet avant modifications'
      })
      showToast(message, 'success')
    } catch (e) {
      showToast(t('Point de restauration non créé : {e}', { e: errorText(e) }), 'error')
    } finally {
      setBusyId(null)
    }
  }

  return (
    <div className="space-y-5 pb-24">
      <div>
        <div className="flex flex-col gap-4 lg:flex-row lg:items-end lg:justify-between">
          <div className="min-w-0 flex-1">
            <h1 className="page-title">{t('Historique et réversibilité')}</h1>
            <p className="page-copy mt-2">
              {t('Reçus réels des nettoyages effectués et sauvegardes des modifications système. Une sauvegarde n’est restaurable que si son empreinte d’intégrité est valide.')}
            </p>
          </div>
          <div className="flex flex-wrap gap-2 lg:shrink-0">
            <button onClick={load} disabled={loading} className="btn-secondary" type="button">
              <RefreshCw className={`h-4 w-4 ${loading ? 'animate-spin' : ''}`} />
              {t('Actualiser')}
            </button>
            <button
              onClick={handleRestorePoint}
              disabled={busyId !== null}
              className="btn-secondary"
              type="button"
            >
              <ShieldCheck className="h-4 w-4" />
              {t('Point de restauration Windows')}
            </button>
          </div>
        </div>
      </div>

      <section className="surface-strong p-5">
        <div className="flex items-center justify-between">
          <h3 className="font-heading text-base font-extrabold text-slate-950 dark:text-white">
            {t('Sauvegardes système')}
          </h3>
          <button
            onClick={handleRestoreAll}
            disabled={busyId !== null || backups.every(entry => entry.restored_at)}
            className="btn-secondary text-xs"
            type="button"
          >
            <RotateCcw className="h-4 w-4" />
            {t('Tout restaurer')}
          </button>
        </div>

        {backups.length === 0 && (
          <p className="mt-3 text-sm font-semibold text-slate-500">
            {t('Aucune sauvegarde : les optimisations appliquées apparaîtront ici.')}
          </p>
        )}

        <div className="mt-4 space-y-2">
          {backups.map(entry => (
            <div
              key={entry.id}
              className="flex flex-wrap items-center justify-between gap-3 rounded-lg border border-slate-200/70 p-3 dark:border-white/10"
            >
              <div className="min-w-0 flex-1 basis-60">
                <p className="truncate text-sm font-bold text-slate-900 dark:text-white">{entry.label}</p>
                <p className="text-xs font-semibold text-slate-500">
                  {formatDate(entry.created_at)} — {entry.items.length}{' '}{t('élément(s) — empreinte')}{' '}
                  {entry.checksum.slice(0, 12)}…
                </p>
              </div>
              <div className="flex items-center gap-2">
                {entry.restored_at ? (
                  <span className="badge-success">{t('Restauré le')}{' '}{formatDate(entry.restored_at)}</span>
                ) : (
                  <button
                    onClick={() => handleRestore(entry.id)}
                    disabled={busyId !== null}
                    className="btn-secondary text-xs"
                    type="button"
                  >
                    <RotateCcw className="h-3.5 w-3.5" />
                    {t('Restaurer')}
                  </button>
                )}
                <button
                  onClick={() => handleDelete(entry.id)}
                  disabled={busyId !== null}
                  className="icon-button h-8 w-8"
                  type="button"
                  aria-label={t('Retirer de l\'historique')}
                >
                  <Trash2 className="h-3.5 w-3.5" />
                </button>
              </div>
            </div>
          ))}
        </div>
      </section>

      <section className="surface-strong p-5">
        <h3 className="font-heading text-base font-extrabold text-slate-950 dark:text-white">
          {t('Reçus de nettoyage')}
        </h3>
        {receipts.length === 0 && (
          <p className="mt-3 text-sm font-semibold text-slate-500">{t('Aucun nettoyage enregistré.')}</p>
        )}
        <div className="mt-4 space-y-2">
          {receipts.map(receipt => {
            const isOpen = expanded === receipt.id
            return (
              <div key={receipt.id} className="rounded-lg border border-slate-200/70 p-3 dark:border-white/10">
                <button
                  onClick={() => setExpanded(isOpen ? null : receipt.id)}
                  className="flex w-full flex-wrap items-center justify-between gap-2 text-left"
                  type="button"
                >
                  <div>
                    <p className="text-sm font-bold text-slate-900 dark:text-white">
                      {formatDate(receipt.started_at)}
                    </p>
                    <p className="text-xs font-semibold text-slate-500">
                      {formatBytes(receipt.total_deleted_bytes)}{' '}{t('supprimés sur')}{' '}
                      {formatBytes(receipt.total_estimated_bytes)}{' '}{t('estimés —')}{' '}{receipt.total_deleted_files}{' '}
                      {t('fichier(s),')}{' '}{receipt.total_errors}{' '}{t('erreur(s)')}
                    </p>
                  </div>
                  <span className={receipt.total_errors > 0 ? 'badge-warning' : 'badge-success'}>
                    {receipt.cancelled ? t('Annulé') : receipt.total_errors > 0 ? t('Partiel') : t('Terminé')}
                  </span>
                </button>

                {isOpen && (
                  <div className="mt-3 space-y-2 border-t border-slate-200/70 pt-3 dark:border-white/10">
                    {receipt.rules.map(rule => (
                      <div key={rule.id} className="text-xs">
                        <p className="font-bold text-slate-800 dark:text-slate-200">
                          {t(rule.name)} — {rule.status}
                        </p>
                        <p className="text-slate-500">
                          {formatBytes(rule.deleted_bytes)}{' '}{t('supprimés,')}{' '}{rule.skipped_files}{' '}{t('ignoré(s),')}{' '}
                          {rule.error_count}{' '}{t('erreur(s)')}
                        </p>
                        {rule.reason && (
                          <p className="flex items-center gap-1 font-semibold text-amber-700 dark:text-warning">
                            <AlertTriangle className="h-3 w-3" />
                            {rule.reason}
                          </p>
                        )}
                      </div>
                    ))}
                  </div>
                )}
              </div>
            )
          })}
        </div>
      </section>

      <p className="flex items-center gap-2 text-xs font-semibold text-slate-500">
        <History className="h-3.5 w-3.5" />
        {t('Les fichiers supprimés par le nettoyage ne sont pas restaurables : seuls les réglages système disposent d’une sauvegarde.')}
      </p>
    </div>
  )
}
