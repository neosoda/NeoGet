import { useEffect, useState } from 'react'
import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { FileCode2, FileText, FolderOpen, Globe, Play } from 'lucide-react'
import { errorText, fieldLabel, getLang, t } from '../i18n'
import { CATEGORIES, type CategoryId, type FindingState, type Report } from '../types'
import { formatDate } from '../utils/format'
import { showToast } from './ToastContainer'
import { ErrorNote, FindingList, PageHeader, Panel, StateMark } from './ui'

const order: FindingState[] = ['critical', 'warning', 'unknown', 'ok', 'not_applicable']

export default function ReportsView({ isAdmin }: { isAdmin: boolean }) {
  const [selected, setSelected] = useState<CategoryId[]>([...CATEGORIES])
  const [anonymize, setAnonymize] = useState(false)
  const [progress, setProgress] = useState<{ done: number; total: number } | null>(null)
  const [report, setReport] = useState<Report | null>(null)
  const [exported, setExported] = useState<string[]>([])
  const [error, setError] = useState<string | null>(null)

  useEffect(() => {
    const pending = listen<{ done: number; total: number }>('audit-progress', event => setProgress(event.payload))
    return () => void pending.then(stop => stop())
  }, [])

  const run = async () => {
    setError(null)
    setReport(null)
    setExported([])
    setProgress({ done: 0, total: selected.length })
    try {
      setReport(await invoke<Report>('build_report', { categories: selected, anonymize, language: getLang() }))
    } catch (e) {
      setError(errorText(e))
    } finally {
      setProgress(null)
    }
  }

  const save = async (format: 'html' | 'json' | 'txt') => {
    try {
      const name = await invoke<string>('export_report', { format })
      setExported(previous => [...previous.filter(item => item !== name), name])
      showToast(t('Rapport enregistré : {name}', { name }), 'success')
    } catch (e) {
      showToast(errorText(e), 'error')
    }
  }

  const open = async (name: string | null) => {
    try {
      await invoke('open_report', { name })
    } catch (e) {
      showToast(errorText(e), 'error')
    }
  }

  const toggle = (id: CategoryId) =>
    setSelected(previous => (previous.includes(id) ? previous.filter(item => item !== id) : CATEGORIES.filter(item => item === id || previous.includes(item))))

  return (
    <div className="space-y-5 pb-24">
      <PageHeader title={t('Audit et rapports')} description={t('Collecte en lecture seule, synthèse des anomalies et export. Rien ne quitte le poste.')}>
        <button onClick={() => open(null)} className="btn-secondary" type="button">
          <FolderOpen className="h-4 w-4" aria-hidden />
          {t('Dossier des rapports')}
        </button>
      </PageHeader>

      <section className="surface-strong p-5">
        <fieldset disabled={progress !== null}>
          <legend className="text-base font-semibold">{t('Catégories à auditer')}</legend>
          <div className="mt-3 grid gap-x-6 gap-y-2 sm:grid-cols-2 lg:grid-cols-4">
            {CATEGORIES.map(id => (
              <label key={id} className="flex items-center gap-2 text-sm">
                <input type="checkbox" checked={selected.includes(id)} onChange={() => toggle(id)} />
                {fieldLabel(`category_${id}`)}
              </label>
            ))}
          </div>
          <div className="mt-4 flex flex-wrap items-center gap-x-6 gap-y-3 border-t border-slate-200 pt-4 dark:border-white/10">
            <button className="text-sm underline underline-offset-4" type="button" onClick={() => setSelected(selected.length === CATEGORIES.length ? [] : [...CATEGORIES])}>
              {selected.length === CATEGORIES.length ? t('Tout désélectionner') : t('Tout sélectionner')}
            </button>
            <label className="flex items-center gap-2 text-sm">
              <input type="checkbox" checked={anonymize} onChange={event => setAnonymize(event.target.checked)} />
              {t('Anonymiser (noms, adresses, numéros de série)')}
            </label>
            <button onClick={run} disabled={selected.length === 0} className="btn-accent ml-auto" type="button">
              <Play className="h-4 w-4" aria-hidden />
              {t("Lancer l'audit")}
            </button>
          </div>
        </fieldset>
        {!isAdmin && (
          <p className="muted-text mt-3 text-sm">
            {t('Sans droits administrateur, certaines données (TPM, SMART, SMBv1) seront signalées comme inconnues.')}
          </p>
        )}
        {progress && (
          <div className="mt-4" role="status">
            <p className="text-sm tabular-nums">{t('{done} catégories sur {total} collectées', progress)}</p>
            <div className="mt-2 h-1.5 overflow-hidden rounded-full bg-slate-200 dark:bg-white/10">
              <div className="h-full bg-accent transition-[width]" style={{ width: `${(progress.done / progress.total) * 100}%` }} />
            </div>
          </div>
        )}
      </section>

      {error && <ErrorNote message={error} onRetry={run} />}

      {report && (
        <Panel title={t('Résultat du {date}', { date: formatDate(report.generated_at) })}>
          <div className="flex flex-wrap items-center gap-x-6 gap-y-2">
            {order.map(state => (
              <span key={state} className="flex items-baseline gap-2">
                <span className="text-xl font-semibold tabular-nums">{report.summary[state]}</span>
                <StateMark state={state} />
              </span>
            ))}
          </div>
          <div className="mt-4 flex flex-wrap items-center gap-2 border-y border-slate-200 py-3 dark:border-white/10">
            <span className="mr-1 text-sm">{t('Exporter en')}</span>
            <button onClick={() => save('html')} className="btn-secondary" type="button"><Globe className="h-4 w-4" aria-hidden />HTML</button>
            <button onClick={() => save('json')} className="btn-secondary" type="button"><FileCode2 className="h-4 w-4" aria-hidden />JSON</button>
            <button onClick={() => save('txt')} className="btn-secondary" type="button"><FileText className="h-4 w-4" aria-hidden />TXT</button>
          </div>
          {exported.length > 0 && (
            <ul className="mt-3 space-y-1 text-sm">
              {exported.map(name => (
                <li key={name}>
                  <button className="break-all text-left underline underline-offset-4" type="button" onClick={() => open(name)}>{name}</button>
                </li>
              ))}
            </ul>
          )}
          <FindingList findings={report.findings} />
        </Panel>
      )}

      <Panel title={t('Automatiser')}>
        <p className="text-sm">{t('Le même exécutable produit ces rapports sans interface, pour un RMM ou une tâche planifiée :')}</p>
        <pre className="console mt-2">NeoGet.exe audit --categories security,storage,updates --format html,json --output C:\Audits</pre>
      </Panel>
    </div>
  )
}
