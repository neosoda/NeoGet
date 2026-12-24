import { useState, type FormEvent } from 'react'
import { invoke } from '@tauri-apps/api/core'
import { errorText, t } from '../i18n'
import type { Row } from '../types'
import { DataTable, ErrorNote, Loading, PageHeader, Panel } from './ui'

const tools = {
  ping: { label: 'Ping', command: 'net_ping', columns: ['sequence', 'status', 'address', 'latency_ms'] },
  traceroute: { label: 'Traceroute', command: 'net_traceroute', columns: ['sequence', 'address', 'latency_ms', 'status'] },
  dns: { label: 'Résolution DNS', command: 'net_resolve', columns: ['name', 'record_type', 'value', 'ttl_secs'] },
  port: { label: 'Port TCP', command: 'net_test_port', columns: ['address', 'port', 'status', 'latency_ms'] }
} as const

type ToolId = keyof typeof tools
const recordTypes = ['A', 'AAAA', 'CNAME', 'MX', 'NS', 'PTR', 'SOA', 'SRV', 'TXT']

export default function NetworkToolsView() {
  const [tool, setTool] = useState<ToolId>('ping')
  const [host, setHost] = useState('')
  const [port, setPort] = useState('443')
  const [recordType, setRecordType] = useState('A')
  const [server, setServer] = useState('')
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const [result, setResult] = useState<{ tool: ToolId; target: string; rows: Row[] } | null>(null)

  const run = async (event: FormEvent) => {
    event.preventDefault()
    setBusy(true)
    setError(null)
    setResult(null)
    try {
      const args =
        tool === 'port' ? { host, port: Number(port) } : tool === 'dns' ? { host, recordType, server: server || null } : { host }
      const rows = await invoke<Row[]>(tools[tool].command, args)
      setResult({ tool, target: tool === 'port' ? `${host}:${port}` : host, rows })
    } catch (e) {
      setError(errorText(e))
    } finally {
      setBusy(false)
    }
  }

  return (
    <div className="space-y-5 pb-24">
      <PageHeader title={t('Tests réseau')} description={t('Joignabilité, chemin, résolution et ouverture de port, depuis ce poste.')} />
      <form onSubmit={run} className="surface-strong space-y-4 p-5">
        <div className="segmented" role="radiogroup" aria-label={t('Test à lancer')}>
          {(Object.keys(tools) as ToolId[]).map(id => (
            <button key={id} type="button" role="radio" aria-checked={tool === id} onClick={() => setTool(id)}>
              {t(tools[id].label)}
            </button>
          ))}
        </div>
        <div className="flex flex-wrap items-end gap-3">
          <label className="min-w-[16rem] flex-1 text-sm">
            <span className="mb-1 block">{t('Nom ou adresse IP')}</span>
            <input className="input-field" value={host} onChange={e => setHost(e.target.value)} placeholder="srv-fichiers.lan" required autoComplete="off" spellCheck={false} />
          </label>
          {tool === 'port' && (
            <label className="w-28 text-sm">
              <span className="mb-1 block">{t('Port')}</span>
              <input className="input-field" type="number" min={1} max={65535} value={port} onChange={e => setPort(e.target.value)} required />
            </label>
          )}
          {tool === 'dns' && (
            <>
              <label className="w-28 text-sm">
                <span className="mb-1 block">{t('Type')}</span>
                <select className="input-field" value={recordType} onChange={e => setRecordType(e.target.value)}>
                  {recordTypes.map(type => <option key={type}>{type}</option>)}
                </select>
              </label>
              <label className="w-52 text-sm">
                <span className="mb-1 block">{t('Serveur DNS (facultatif)')}</span>
                <input className="input-field" value={server} onChange={e => setServer(e.target.value)} autoComplete="off" spellCheck={false} />
              </label>
            </>
          )}
          <button className="btn-accent" disabled={busy || !host.trim()} type="submit">{t('Lancer le test')}</button>
        </div>
      </form>
      {busy && <Loading label={tool === 'traceroute' ? t('Mesure de chaque saut, jusqu’à deux minutes…') : t('Test en cours…')} />}
      {error && <ErrorNote message={error} />}
      {result && (
        <Panel title={t('{label} : {value}', { label: t(tools[result.tool].label), value: result.target })}>
          <DataTable rows={result.rows} columns={[...tools[result.tool].columns]} empty={t('Aucune réponse pour cette requête.')} />
        </Panel>
      )}
    </div>
  )
}
