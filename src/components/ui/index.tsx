import { useMemo, useState, type ReactNode } from 'react'
import {
  AlertOctagon,
  AlertTriangle,
  ArrowDown,
  ArrowUp,
  CheckCircle2,
  HelpCircle,
  MinusCircle,
  RefreshCw,
  Search,
  ShieldAlert
} from 'lucide-react'
import { invoke } from '@tauri-apps/api/core'
import { errorText, fieldLabel, t } from '../../i18n'
import type { Finding, FindingState, Row, SectionIssue } from '../../types'
import { formatDate, formatNumber, formatValue } from '../../utils/format'
import { showToast } from '../ToastContainer'

export function PageHeader({ title, description, children }: { title: string; description?: string; children?: ReactNode }) {
  return (
    <div className="flex flex-wrap items-end justify-between gap-x-6 gap-y-3">
      <div>
        <h1 className="page-title">{title}</h1>
        {description && <p className="page-copy mt-1">{description}</p>}
      </div>
      {children && <div className="flex flex-wrap items-center gap-2">{children}</div>}
    </div>
  )
}

export function RefreshButton({ loading, onClick, at }: { loading: boolean; onClick: () => void; at?: string }) {
  return (
    <>
      {at && <span className="muted-text text-xs">{t('Relevé le {date}', { date: formatDate(at) })}</span>}
      <button onClick={onClick} disabled={loading} className="btn-secondary" type="button">
        <RefreshCw className={`h-4 w-4 ${loading ? 'animate-spin' : ''}`} aria-hidden />
        {loading ? t('Lecture…') : t('Actualiser')}
      </button>
    </>
  )
}

export function Loading({ label }: { label?: string }) {
  return (
    <div className="muted-text flex items-center gap-3 py-10 text-sm" role="status">
      <RefreshCw className="h-4 w-4 animate-spin" aria-hidden />
      {label ?? t('Lecture des informations du poste…')}
    </div>
  )
}

export function Empty({ children }: { children: ReactNode }) {
  return <p className="muted-text py-6 text-sm">{children}</p>
}

export function ErrorNote({ message, onRetry }: { message: string; onRetry?: () => void }) {
  return (
    <div className="flex flex-wrap items-start gap-3 rounded-lg border border-error/30 bg-error/10 p-4 text-sm" role="alert">
      <AlertTriangle className="mt-0.5 h-4 w-4 shrink-0 text-rose-600 dark:text-error" aria-hidden />
      <p className="min-w-0 flex-1 break-words">{message}</p>
      {onRetry && (
        <button onClick={onRetry} className="btn-secondary" type="button">{t('Réessayer')}</button>
      )}
    </div>
  )
}

export async function relaunchAsAdmin() {
  try {
    await invoke('relaunch_as_admin')
  } catch (e) {
    showToast(errorText(e), 'error')
  }
}

/** Données non lues : la cause est toujours affichée. */
export function Issues({ issues, isAdmin }: { issues: SectionIssue[]; isAdmin: boolean }) {
  if (issues.length === 0) return null
  const denied = issues.some(issue => issue.code === 'denied')
  const reason = {
    denied: t('droits administrateur requis'),
    unsupported: t('non pris en charge sur ce poste'),
    error: t('lecture impossible')
  }
  return (
    <div className="flex flex-wrap items-start justify-between gap-3 rounded-lg border border-slate-300 px-4 py-3 text-sm dark:border-white/15">
      <div className="min-w-0">
        <p className="font-semibold">{t('Données indisponibles')}</p>
        <ul className="muted-text mt-1 space-y-0.5">
          {issues.map(issue => (
            <li key={issue.scope} title={issue.message}>
              {t('{label} : {value}', { label: fieldLabel(issue.scope), value: reason[issue.code] ?? reason.error })}
            </li>
          ))}
        </ul>
      </div>
      {denied && !isAdmin && (
        <button onClick={relaunchAsAdmin} className="btn-secondary" type="button">
          <ShieldAlert className="h-4 w-4" aria-hidden />
          {t('Relancer en administrateur')}
        </button>
      )}
    </div>
  )
}

const states: Record<FindingState, { icon: typeof CheckCircle2; className: string; label: string }> = {
  critical: { icon: AlertOctagon, className: 'text-rose-600 dark:text-error', label: 'Critique' },
  warning: { icon: AlertTriangle, className: 'text-amber-700 dark:text-warning', label: 'À corriger' },
  unknown: { icon: HelpCircle, className: 'text-sky-700 dark:text-primary', label: 'Inconnu' },
  not_applicable: { icon: MinusCircle, className: 'text-slate-500 dark:text-slate-400', label: 'Non applicable' },
  ok: { icon: CheckCircle2, className: 'text-emerald-700 dark:text-success', label: 'Conforme' }
}

export function StateMark({ state }: { state: FindingState }) {
  const { icon: Icon, className, label } = states[state]
  return (
    <span className={`inline-flex items-center gap-1.5 whitespace-nowrap text-sm font-semibold ${className}`}>
      <Icon className="h-4 w-4 shrink-0" aria-hidden />
      {t(label)}
    </span>
  )
}

/** Les textes déjà traduits (rapport) n'ont pas d'entrée et sont rendus tels quels. */
export function FindingList({ findings, action }: { findings: Finding[]; action?: (finding: Finding) => ReactNode }) {
  return (
    <ul className="divide-y divide-slate-200 dark:divide-white/10">
      {findings.map((finding, index) => (
        <li key={`${finding.id}-${index}`} className="grid gap-x-4 gap-y-1 py-3 sm:items-start sm:grid-cols-[8.5rem_minmax(0,1fr)_auto]">
          <StateMark state={finding.state} />
          <div className="min-w-0 text-sm">
            <p className="font-semibold">{t(finding.title)}</p>
            <p className="muted-text break-words">{t(finding.detail, finding.params)}</p>
            {finding.advice && <p className="mt-0.5">{t(finding.advice)}</p>}
          </div>
          {action && <div className="sm:justify-self-end">{action(finding)}</div>}
        </li>
      ))}
    </ul>
  )
}

export function Facts({ data, keys }: { data: Row; keys?: string[] }) {
  const names = keys ?? Object.keys(data).filter(key => typeof data[key] !== 'object' || data[key] === null || Array.isArray(data[key]))
  return (
    <dl className="grid gap-x-8 gap-y-3 sm:grid-cols-2 xl:grid-cols-3">
      {names.map(key => (
        <div key={key} className="min-w-0">
          <dt className="muted-text text-xs">{fieldLabel(key)}</dt>
          <dd className={`break-words text-sm font-medium ${data[key] == null ? 'muted-text' : ''}`}>
            {formatValue(key, data[key])}
          </dd>
        </div>
      ))}
    </dl>
  )
}

export function Meter({ label, percent, detail }: { label: string; percent: number | null; detail?: string }) {
  const tone = percent === null ? '' : percent >= 90 ? 'bg-error' : percent >= 80 ? 'bg-warning' : 'bg-accent'
  return (
    <div>
      <div className="flex items-baseline justify-between gap-3 text-sm">
        <span className="min-w-0 truncate font-medium">{label}</span>
        <span className="tabular-nums">{percent === null ? t('Indisponible') : `${formatNumber(percent, 0)} %`}</span>
      </div>
      <div
        className="mt-1.5 h-1.5 overflow-hidden rounded-full bg-slate-200 dark:bg-white/10"
        role="meter"
        aria-label={label}
        aria-valuemin={0}
        aria-valuemax={100}
        aria-valuenow={percent ?? undefined}
      >
        {percent !== null && <div className={`h-full ${tone}`} style={{ width: `${Math.min(100, percent)}%` }} />}
      </div>
      {detail && <p className="muted-text mt-1 text-xs tabular-nums">{detail}</p>}
    </div>
  )
}

function compare(a: unknown, b: unknown): number {
  if (a == null || b == null) return a == null ? (b == null ? 0 : -1) : 1
  if (typeof a === 'number' && typeof b === 'number') return a - b
  return String(a).localeCompare(String(b), undefined, { numeric: true, sensitivity: 'base' })
}

const PAGE = 150

export function DataTable({
  rows,
  columns,
  sort,
  actions,
  empty
}: {
  rows: Row[]
  columns: string[]
  sort?: { key: string; desc?: boolean }
  actions?: (row: Row) => ReactNode
  empty?: string
}) {
  const [query, setQuery] = useState('')
  const [order, setOrder] = useState(sort)
  const [limit, setLimit] = useState(PAGE)

  const visible = useMemo(() => {
    const needle = query.trim().toLowerCase()
    const found = needle
      ? rows.filter(row => columns.some(key => formatValue(key, row[key]).toLowerCase().includes(needle)))
      : rows
    if (!order) return found
    const sorted = [...found].sort((a, b) => compare(a[order.key], b[order.key]))
    return order.desc ? sorted.reverse() : sorted
  }, [rows, columns, query, order])

  if (rows.length === 0) return <Empty>{empty ?? t('Aucun élément.')}</Empty>

  return (
    <div>
      {rows.length > 8 && (
        <div className="mb-2 flex items-center gap-3">
          <div className="relative w-full max-w-sm">
            <Search className="pointer-events-none absolute left-3 top-1/2 h-4 w-4 -translate-y-1/2 text-slate-400" aria-hidden />
            <input
              value={query}
              onChange={event => setQuery(event.target.value)}
              placeholder={t('Filtrer…')}
              aria-label={t('Filtrer…')}
              className="input-field py-2 pl-9"
            />
          </div>
          {query && (
            <span className="muted-text whitespace-nowrap text-sm tabular-nums">
              {t('{shown} sur {total}', { shown: visible.length, total: rows.length })}
            </span>
          )}
        </div>
      )}
      <div className="overflow-x-auto">
        <table className="data-table">
          <thead>
            <tr>
              {columns.map(key => {
                const active = order?.key === key
                return (
                  <th key={key} aria-sort={active ? (order.desc ? 'descending' : 'ascending') : undefined}>
                    <button type="button" onClick={() => setOrder({ key, desc: active ? !order.desc : false })}>
                      {fieldLabel(key)}
                      {active && (order.desc ? <ArrowDown className="h-3 w-3" aria-hidden /> : <ArrowUp className="h-3 w-3" aria-hidden />)}
                    </button>
                  </th>
                )
              })}
              {actions && <th><span className="sr-only">{t('Actions')}</span></th>}
            </tr>
          </thead>
          <tbody>
            {visible.slice(0, limit).map((row, index) => (
              <tr key={index}>
                {columns.map(key => (
                  <td key={key} className={typeof row[key] === 'string' && String(row[key]).length > 40 ? 'min-w-[16rem]' : 'whitespace-nowrap tabular-nums'}>
                    {row[key] == null ? <span className="muted-text" title={t('Non renseigné')}>—</span> : formatValue(key, row[key])}
                  </td>
                ))}
                {actions && <td className="text-right">{actions(row)}</td>}
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      {visible.length === 0 && <Empty>{t('Aucun résultat pour ce filtre.')}</Empty>}
      {visible.length > limit && (
        <button onClick={() => setLimit(limit + PAGE * 4)} className="btn-secondary mt-3" type="button">
          {t('Afficher plus ({count} restants)', { count: visible.length - limit })}
        </button>
      )}
    </div>
  )
}

export function Panel({ title, count, children }: { title: string; count?: number; children: ReactNode }) {
  return (
    <section className="surface-strong p-5">
      <h2 className="mb-3 flex items-baseline gap-2 text-base font-semibold">
        {title}
        {count !== undefined && <span className="muted-text text-sm font-normal tabular-nums">{count}</span>}
      </h2>
      {children}
    </section>
  )
}
