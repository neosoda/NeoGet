import { useCallback, useEffect, useRef, useState } from 'react'
import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { Lock, Square, Wrench } from 'lucide-react'
import { errorText, t } from '../i18n'
import type { RepairInfo, RepairProgress, RepairResult } from '../types'
import { riskBadgeClass, riskLabel } from '../utils/format'
import { ErrorNote, Loading, PageHeader, Panel, relaunchAsAdmin } from './ui'

const groups: Array<[RepairInfo['group'], string]> = [
  ['system', 'Intégrité de Windows'],
  ['updates', 'Mises à jour et WinGet'],
  ['network', 'Réseau'],
  ['security', 'Sécurité']
]

const outcomes: Record<RepairResult['status'], string> = {
  success: 'Terminé sans erreur',
  failed: "L'outil a signalé une erreur",
  cancelled: 'Interrompu à votre demande',
  timed_out: 'Interrompu : délai maximal atteint'
}

export default function RepairView({ isAdmin, focus }: { isAdmin: boolean; focus?: string | null }) {
  const [repairs, setRepairs] = useState<RepairInfo[] | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [confirming, setConfirming] = useState<string | null>(null)
  const [running, setRunning] = useState<string | null>(null)
  const [stopping, setStopping] = useState(false)
  const [lines, setLines] = useState<string[]>([])
  const [percent, setPercent] = useState<number | null>(null)
  const [result, setResult] = useState<RepairResult | null>(null)
  const consoleRef = useRef<HTMLPreElement>(null)
  const panelRef = useRef<HTMLDivElement>(null)

  useEffect(() => {
    invoke<RepairInfo[]>('list_repairs').then(setRepairs, e => setError(errorText(e)))
  }, [])

  useEffect(() => {
    if (focus && repairs) {
      setConfirming(focus)
      document.getElementById(`repair-${focus}`)?.scrollIntoView({ block: 'center' })
    }
  }, [focus, repairs])

  useEffect(() => {
    const pending = listen<RepairProgress>('repair-progress', ({ payload }) => {
      setPercent(payload.percent)
      // Un outil réécrit sa ligne de progression : elle remplace la précédente.
      setLines(previous => {
        const replace = payload.percent !== null && /%/.test(previous[previous.length - 1] ?? '')
        return [...(replace ? previous.slice(0, -1) : previous.slice(-400)), payload.line]
      })
    })
    return () => void pending.then(stop => stop())
  }, [])

  useEffect(() => {
    consoleRef.current?.scrollTo({ top: consoleRef.current.scrollHeight })
  }, [lines])

  const run = useCallback(async (repair: RepairInfo) => {
    setConfirming(null)
    setRunning(repair.id)
    setStopping(false)
    setLines([])
    setPercent(null)
    setResult(null)
    setError(null)
    requestAnimationFrame(() => panelRef.current?.scrollIntoView({ block: 'nearest' }))
    try {
      setResult(await invoke<RepairResult>('run_repair', { id: repair.id, confirmed: repair.risk !== 'none' }))
    } catch (e) {
      setError(errorText(e))
    } finally {
      setRunning(null)
      setPercent(null)
    }
  }, [])

  const current = repairs?.find(repair => repair.id === running)

  return (
    <div className="space-y-5 pb-24">
      <PageHeader title={t('Réparations')} description={t('Outils natifs de Windows. La commande exacte est affichée avant son lancement, puis sa sortie en direct.')}>
        {!isAdmin && (
          <button onClick={relaunchAsAdmin} className="btn-secondary" type="button" disabled={running !== null}>
            <Lock className="h-4 w-4" aria-hidden />
            {t('Relancer en administrateur')}
          </button>
        )}
      </PageHeader>

      {error && <ErrorNote message={error} />}

      {(running || result) && (
        <div ref={panelRef} className="surface-strong p-5">
          <div className="flex flex-wrap items-center justify-between gap-3">
            <div role="status">
              <p className="font-semibold">
                {t(repairs?.find(r => r.id === (running ?? result?.id))?.title ?? '')}
              </p>
              <p className="muted-text text-sm">
                {running
                  ? percent !== null
                    ? t('En cours : {percent} % annoncés par l’outil', { percent: Math.round(percent) })
                    : t('En cours. Cet outil n’indique pas toujours sa progression.')
                  : result && t(outcomes[result.status])}
                {result?.exit_code != null && ` (${t('code {code}', { code: result.exit_code })})`}
              </p>
            </div>
            {current?.cancellable && (
              <button
                onClick={() => {
                  setStopping(true)
                  void invoke('cancel_repair')
                }}
                disabled={stopping}
                className="btn-secondary"
                type="button"
              >
                <Square className="h-4 w-4" aria-hidden />
                {stopping ? t('Arrêt en cours…') : t('Interrompre')}
              </button>
            )}
          </div>
          {percent !== null && (
            <div className="mt-3 h-1.5 overflow-hidden rounded-full bg-slate-200 dark:bg-white/10">
              <div className="h-full bg-accent transition-[width]" style={{ width: `${percent}%` }} />
            </div>
          )}
          {result?.verdict && <p className="mt-3 text-sm font-semibold">{t(result.verdict)}</p>}
          {result?.reboot && <p className="mt-1 text-sm">{t('Redémarrez le poste pour finaliser cette réparation.')}</p>}
          <pre ref={consoleRef} className="console mt-3" tabIndex={0} aria-label={t('Sortie de la commande')}>{lines.join('\n')}</pre>
        </div>
      )}

      {!repairs && !error && <Loading />}
      {repairs &&
        groups.map(([group, title]) => (
          <Panel key={group} title={t(title)}>
            <ul className="divide-y divide-slate-200 dark:divide-white/10">
              {repairs
                .filter(repair => repair.group === group)
                .map(repair => {
                  const locked = repair.admin && !isAdmin
                  return (
                    <li key={repair.id} id={`repair-${repair.id}`} className="flex flex-wrap items-start justify-between gap-x-6 gap-y-3 py-4 first:pt-1 last:pb-1">
                      <div className="min-w-0 flex-1 basis-80">
                        <p className="flex flex-wrap items-center gap-2 text-sm font-semibold">
                          {t(repair.title)}
                          {repair.risk === 'none' ? (
                            <span className="badge-neutral">{t('Lecture seule')}</span>
                          ) : (
                            <span className={riskBadgeClass(repair.risk)}>{riskLabel(repair.risk)}</span>
                          )}
                        </p>
                        <p className="muted-text mt-0.5 text-sm">{t(repair.description)}</p>
                        {repair.commands.map(command => (
                          <code key={command} className="mt-1 block break-all text-xs">{command}</code>
                        ))}
                      </div>
                      {confirming === repair.id && repair.risk !== 'none' && !locked ? (
                        <div className="flex flex-wrap items-center gap-2">
                          <span className="text-sm">{t('Modifier le système ?')}</span>
                          <button onClick={() => run(repair)} disabled={running !== null} className="btn-primary" type="button">{t('Confirmer')}</button>
                          <button onClick={() => setConfirming(null)} className="btn-secondary" type="button">{t('Annuler')}</button>
                        </div>
                      ) : (
                        <button
                          onClick={() => (repair.risk === 'none' ? run(repair) : setConfirming(repair.id))}
                          disabled={locked || running !== null}
                          title={locked ? t('Droits administrateur requis') : undefined}
                          className="btn-secondary"
                          type="button"
                        >
                          {locked ? <Lock className="h-4 w-4" aria-hidden /> : <Wrench className="h-4 w-4" aria-hidden />}
                          {repair.risk === 'none' ? t('Vérifier') : t('Réparer')}
                        </button>
                      )}
                    </li>
                  )
                })}
            </ul>
          </Panel>
        ))}
    </div>
  )
}
