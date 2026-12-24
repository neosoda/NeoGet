import { useEffect, useState } from 'react'
import { invoke } from '@tauri-apps/api/core'
import { ArrowRight, Wrench } from 'lucide-react'
import { t } from '../i18n'
import { useFindings, useSection } from '../hooks/useSection'
import { viewForCategory, type ViewId } from '../navigation'
import type { CleanupReceipt, Finding, Row } from '../types'
import { formatBytes, formatDate, formatDuration } from '../utils/format'
import { Empty, ErrorNote, FindingList, Loading, Meter, PageHeader, Panel, RefreshButton, relaunchAsAdmin } from './ui'

interface Volume { drive_letter: string; label: string | null; size_bytes: number; free_bytes: number }

const shortcuts: Array<[ViewId, string]> = [
  ['updates', 'Mettre à jour les logiciels'],
  ['cleanup', 'Libérer de l’espace'],
  ['startup', 'Gérer le démarrage'],
  ['network_tools', 'Tester le réseau'],
  ['repair', 'Réparer Windows'],
  ['reports', 'Auditer le poste']
]

export default function DashboardView({
  isAdmin,
  onNavigate,
  onRepair
}: {
  isAdmin: boolean
  onNavigate: (view: ViewId) => void
  onRepair: (id: string) => void
}) {
  const system = useSection('system')
  const performance = useSection('performance')
  const storage = useSection('storage')
  const health = useFindings(['system', 'storage', 'security', 'drivers', 'network', 'performance', 'services', 'events'])
  // Interroge le service de mise à jour : chargé à part pour ne rien bloquer.
  const updates = useFindings(['updates'])
  const [lastCleanup, setLastCleanup] = useState<CleanupReceipt | null>(null)

  useEffect(() => {
    invoke<CleanupReceipt[]>('cleanup_history').then(list => setLastCleanup(list[0] ?? null), () => setLastCleanup(null))
  }, [])

  const loading = system.loading || performance.loading || storage.loading || health.loading || updates.loading
  const refresh = () => {
    // Les constats relisent les sections : une seule demande suffit.
    void health.refresh().then(() => {
      void system.reload()
      void performance.reload()
      void storage.reload()
    })
    void updates.refresh()
  }

  const os = system.section?.data?.os as Row | null | undefined
  const computer = system.section?.data?.computer as Row | null | undefined
  const memory = performance.section?.data?.memory as { total_bytes: number; free_bytes: number; used_percent: number } | null | undefined
  const volumes = (storage.section?.data?.volumes ?? null) as Volume[] | null
  const all = [...(health.findings ?? []), ...(updates.findings ?? [])]
  const problems = all.filter(f => f.state === 'critical' || f.state === 'warning').sort((a, b) => Number(b.state === 'critical') - Number(a.state === 'critical'))
  const unknown = all.filter(f => f.state === 'unknown').length
  const checked = all.length - unknown

  const machine = [
    os && [os.caption, os.display_version].filter(Boolean).join(' '),
    os && `build ${os.build}${os.build_revision ? `.${os.build_revision}` : ''}`,
    computer && [computer.manufacturer, computer.model].filter(Boolean).join(' '),
    os?.uptime_secs != null && t('actif depuis {duration}', { duration: formatDuration(os.uptime_secs as number) })
  ].filter(Boolean).join(' · ')

  return (
    <div className="space-y-6 pb-24">
      <PageHeader title={computer?.host_name ? String(computer.host_name) : t('Ce poste')} description={machine || (system.loading ? t('Lecture…') : t('Identification du poste indisponible.'))}>
        <RefreshButton loading={loading} onClick={refresh} />
      </PageHeader>

      <div className="grid gap-6 xl:grid-cols-[minmax(0,1fr)_320px]">
        <Panel title={t('À traiter')} count={health.findings ? problems.length : undefined}>
          {health.error && <ErrorNote message={health.error} onRetry={refresh} />}
          {!health.findings && health.loading && <Loading label={t('Contrôle du poste…')} />}
          {health.findings && problems.length === 0 && (
            <Empty>{t('Aucune anomalie parmi les {count} contrôles effectués.', { count: checked })}</Empty>
          )}
          {problems.length > 0 && (
            <FindingList
              findings={problems}
              action={(finding: Finding) =>
                finding.action ? (
                  <button onClick={() => onRepair(finding.action as string)} className="btn-secondary" type="button">
                    <Wrench className="h-4 w-4" aria-hidden />
                    {t('Réparer')}
                  </button>
                ) : (
                  <button onClick={() => onNavigate(viewForCategory[finding.category])} className="btn-secondary" type="button">
                    {t('Ouvrir')}
                    <ArrowRight className="h-4 w-4" aria-hidden />
                  </button>
                )
              }
            />
          )}
          {updates.loading && <p className="muted-text mt-2 text-sm" role="status">{t('Recherche des mises à jour Windows en cours…')}</p>}
          {unknown > 0 && (
            <p className="muted-text mt-3 border-t border-slate-200 pt-3 text-sm dark:border-white/10">
              {t('{count} contrôle(s) sans réponse, non comptés comme conformes.', { count: unknown })}{' '}
              {!isAdmin && (
                <button onClick={relaunchAsAdmin} className="underline underline-offset-4" type="button">{t('Relancer en administrateur')}</button>
              )}
            </p>
          )}
        </Panel>

        <aside className="space-y-6">
          <Panel title={t('Ressources')}>
            {performance.section || storage.section ? (
              <div className="space-y-4">
                <Meter label={t('Processeur')} percent={(performance.section?.data?.cpu_percent as number | null | undefined) ?? null} />
                <Meter label={t('Mémoire')} percent={memory?.used_percent ?? null} detail={memory ? t('{free} libres sur {total}', { free: formatBytes(memory.free_bytes), total: formatBytes(memory.total_bytes) }) : undefined} />
                {volumes?.map(volume => (
                  <Meter
                    key={volume.drive_letter}
                    label={[volume.drive_letter, volume.label].filter(Boolean).join(' ')}
                    percent={volume.size_bytes > 0 ? (1 - volume.free_bytes / volume.size_bytes) * 100 : null}
                    detail={t('{free} libres sur {total}', { free: formatBytes(volume.free_bytes), total: formatBytes(volume.size_bytes) })}
                  />
                ))}
              </div>
            ) : (
              <Loading />
            )}
          </Panel>
          <Panel title={t('Accès rapide')}>
            <ul className="-mx-2">
              {shortcuts.map(([view, label]) => (
                <li key={view}>
                  <button onClick={() => onNavigate(view)} type="button" className="flex w-full items-center justify-between rounded-md px-2 py-2 text-left text-sm font-medium hover:bg-slate-100 dark:hover:bg-white/[0.06]">
                    {t(label)}
                    <ArrowRight className="h-3.5 w-3.5 text-slate-400" aria-hidden />
                  </button>
                </li>
              ))}
            </ul>
            <p className="muted-text mt-3 text-xs">
              {lastCleanup
                ? t('Dernier nettoyage le {date} : {size} supprimés.', { date: formatDate(lastCleanup.started_at), size: formatBytes(lastCleanup.total_deleted_bytes) })
                : t('Aucun nettoyage effectué.')}
            </p>
          </Panel>
        </aside>
      </div>
    </div>
  )
}
