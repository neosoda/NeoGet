import { useState } from 'react'
import { t } from '../i18n'
import { useSection } from '../hooks/useSection'
import type { Row } from '../types'
import { formatBytes, formatDuration } from '../utils/format'
import { DataTable, ErrorNote, Issues, Loading, Meter, PageHeader, Panel, RefreshButton } from './ui'

const columns = ['process_name', 'process_id', 'cpu_percent', 'memory_bytes', 'io_bytes_per_sec', 'threads', 'path']

export default function PerformanceView({ isAdmin }: { isAdmin: boolean }) {
  const [live, setLive] = useState(false)
  const { section, loading, error, refresh } = useSection('performance', live ? 5000 : undefined)
  const data = section?.data
  const memory = data?.memory as { total_bytes: number; free_bytes: number; used_percent: number } | null | undefined
  const disks = (data?.disk_activity ?? []) as Array<{ drive_letter: string; busy_percent: number; read_bytes_per_sec: number; write_bytes_per_sec: number }>

  return (
    <div className="space-y-5 pb-24">
      <PageHeader title={t('Processus et ressources')} description={t('Consommation mesurée par les compteurs de performance de Windows.')}>
        <label className="flex items-center gap-2 text-sm">
          <input type="checkbox" checked={live} onChange={event => setLive(event.target.checked)} />
          {t('Suivi toutes les 5 s')}
        </label>
        <RefreshButton loading={loading} onClick={refresh} at={section?.collected_at} />
      </PageHeader>
      {error && <ErrorNote message={error} onRetry={refresh} />}
      {!section && loading && <Loading />}
      {section && <Issues issues={section.issues} isAdmin={isAdmin} />}
      {data && (
        <>
          <div className="grid gap-x-8 gap-y-5 sm:grid-cols-2 xl:grid-cols-4">
            <Meter label={t('Processeur')} percent={data.cpu_percent as number | null} detail={data.uptime_secs ? t('Actif depuis {duration}', { duration: formatDuration(data.uptime_secs as number) }) : undefined} />
            <Meter label={t('Mémoire')} percent={memory?.used_percent ?? null} detail={memory ? t('{free} libres sur {total}', { free: formatBytes(memory.free_bytes), total: formatBytes(memory.total_bytes) }) : undefined} />
            {disks.map(disk => (
              <Meter key={disk.drive_letter} label={t('Activité de {drive}', { drive: disk.drive_letter })} percent={disk.busy_percent} detail={t('Lecture {read}/s, écriture {write}/s', { read: formatBytes(disk.read_bytes_per_sec), write: formatBytes(disk.write_bytes_per_sec) })} />
            ))}
          </div>
          {Array.isArray(data.processes) && (
            <Panel title={t('Processus')} count={data.processes.length}>
              <DataTable rows={data.processes as Row[]} columns={columns} sort={{ key: 'memory_bytes', desc: true }} />
            </Panel>
          )}
        </>
      )}
    </div>
  )
}
