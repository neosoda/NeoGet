import type { ReactNode } from 'react'
import { fieldLabel, t } from '../i18n'
import { useFindings, useSection } from '../hooks/useSection'
import type { CategoryId, Row, Section } from '../types'
import { DataTable, Empty, ErrorNote, Facts, FindingList, Issues, Loading, PageHeader, Panel, RefreshButton } from './ui'

type Block =
  /** Champs simples d'un objet ; `path` vide désigne la racine. */
  | { kind: 'facts'; path?: string; keys?: string[] }
  /** Une fiche par élément, pour les objets trop larges pour un tableau. */
  | { kind: 'cards'; path: string; columns: string[] }
  /** Liste filtrable et triable. */
  | { kind: 'table'; path: string; columns: string[]; sort?: { key: string; desc?: boolean }; empty?: string }

export interface InventoryConfig {
  category: CategoryId
  title: string
  description: string
  /** Affiche les constats de la catégorie avant les données. */
  findings?: boolean
  blocks: Block[]
}

/** Pages d'inventaire : une description de colonnes suffit à définir une page. */
export const inventories = {
  hardware: {
    category: 'hardware',
    title: 'Matériel',
    description: 'Processeur, mémoire, carte mère, firmware, graphismes et batterie.',
    blocks: [
      { kind: 'table', path: 'processors', columns: ['name', 'cores', 'threads', 'max_clock_mhz', 'l3_cache_bytes', 'socket', 'virtualization_enabled'] },
      { kind: 'table', path: 'memory_modules', columns: ['slot', 'capacity_bytes', 'memory_type', 'speed_mts', 'configured_mts', 'manufacturer', 'part_number'], empty: 'Windows ne décrit aucune barrette, ce qui est normal sur une machine virtuelle.' },
      { kind: 'table', path: 'graphics', columns: ['name', 'vram_bytes', 'driver_version', 'driver_date', 'resolution', 'refresh_hz'] },
      { kind: 'facts', path: 'board' },
      { kind: 'facts', path: 'bios' },
      { kind: 'table', path: 'batteries', columns: ['name', 'charge_percent', 'power_state', 'design_capacity_mwh', 'full_capacity_mwh', 'wear_percent', 'cycle_count'], empty: 'Aucune batterie sur ce poste.' },
      { kind: 'table', path: 'thermal_zones', columns: ['zone', 'temperature_celsius'], empty: 'Aucune sonde fiable exposée par le firmware.' }
    ]
  },
  disks: {
    category: 'storage',
    title: 'Disques et volumes',
    description: 'État de santé annoncé par les disques, volumes et partitions.',
    findings: true,
    blocks: [
      { kind: 'table', path: 'disks', columns: ['name', 'media_type', 'bus_type', 'size_bytes', 'health', 'smart_failure_predicted', 'temperature_celsius', 'wear_percent', 'power_on_hours', 'firmware'] },
      { kind: 'table', path: 'volumes', columns: ['drive_letter', 'label', 'filesystem', 'size_bytes', 'free_bytes', 'free_percent'] },
      { kind: 'table', path: 'partitions', columns: ['disk_number', 'partition_number', 'drive_letter', 'size_bytes', 'boot', 'system'] }
    ]
  },
  drivers: {
    category: 'drivers',
    title: 'Périphériques et pilotes',
    description: 'Périphériques signalés en erreur par Windows et inventaire des pilotes.',
    blocks: [
      { kind: 'table', path: 'problem_devices', columns: ['name', 'device_class', 'error_code', 'hardware_id'], empty: 'Aucun périphérique en erreur.' },
      { kind: 'table', path: 'drivers', columns: ['name', 'device_class', 'provider', 'driver_version', 'driver_date', 'signed'] }
    ]
  },
  adapters: {
    category: 'network',
    title: 'Interfaces réseau',
    description: 'Cartes physiques et virtuelles, adressage, DNS, DHCP et Wi-Fi.',
    findings: true,
    blocks: [
      { kind: 'cards', path: 'adapters', columns: ['state', 'link_mbps', 'mac_address', 'ipv4_addresses', 'gateway_addresses', 'dns_addresses', 'dhcp_enabled', 'dhcp_server_address', 'dhcp_lease_expires_at', 'ipv6_addresses', 'profile_category', 'virtual'] },
      { kind: 'facts', path: 'wifi' },
      { kind: 'facts', path: 'proxy' },
      { kind: 'table', path: 'known_networks', columns: ['profile_name', 'wireless', 'profile_category'], empty: 'Aucun réseau mémorisé.' }
    ]
  },
  connections: {
    category: 'connections',
    title: 'Connexions et routage',
    description: 'Ports en écoute, connexions actives, voisins réseau et table de routage.',
    blocks: [
      { kind: 'table', path: 'tcp_connections', columns: ['state', 'local_address', 'local_port', 'remote_address', 'remote_port', 'process_name', 'process_id'] },
      { kind: 'table', path: 'udp_endpoints', columns: ['local_address', 'local_port', 'process_name', 'process_id'] },
      { kind: 'table', path: 'neighbors', columns: ['ip_address', 'mac_address', 'state', 'interface'], empty: 'Aucun voisin réseau connu.' },
      { kind: 'table', path: 'routes', columns: ['destination_address', 'next_hop_address', 'route_metric', 'interface'] }
    ]
  },
  security: {
    category: 'security',
    title: 'État de la sécurité',
    description: 'Protections de Windows, avec les états non applicables ou inconnus clairement séparés.',
    findings: true,
    blocks: [
      { kind: 'facts', path: 'defender' },
      { kind: 'table', path: 'antivirus_products', columns: ['name', 'enabled', 'up_to_date'], empty: 'Aucun antivirus déclaré auprès de Windows.' },
      { kind: 'table', path: 'firewall', columns: ['profile_category', 'enabled', 'inbound_action', 'outbound_action'] },
      { kind: 'table', path: 'bitlocker', columns: ['drive_letter', 'protection', 'system'] },
      { kind: 'facts', path: 'tpm' },
      { kind: 'facts', path: 'uac' },
      { kind: 'facts', path: 'remote_desktop' }
    ]
  },
  accounts: {
    category: 'security',
    title: 'Comptes et stratégies',
    description: 'Comptes et groupes locaux, administrateurs du poste et stratégies de groupe appliquées.',
    blocks: [
      { kind: 'table', path: 'accounts', columns: ['account_name', 'enabled', 'built_in', 'password_required', 'password_changed_at', 'last_logon_at'] },
      { kind: 'table', path: 'administrators', columns: ['account_name', 'kind'] },
      { kind: 'table', path: 'group_policies', columns: ['scope', 'policy_name'], empty: 'Aucune stratégie de groupe appliquée.' },
      { kind: 'table', path: 'groups', columns: ['group_name', 'description'] }
    ]
  },
  windows_update: {
    category: 'updates',
    title: 'Windows Update',
    description: 'Mises à jour en attente, stratégie appliquée et historique. La recherche interroge le service de mise à jour et peut durer plusieurs minutes.',
    findings: true,
    blocks: [
      { kind: 'table', path: 'pending', columns: ['title', 'kb', 'security', 'severity', 'driver', 'downloaded'], empty: 'Aucune mise à jour en attente.' },
      { kind: 'facts', path: 'policy' },
      { kind: 'table', path: 'history', columns: ['installed_at', 'title', 'result', 'error_code'], sort: { key: 'installed_at', desc: true }, empty: 'Aucun historique.' }
    ]
  },
  events: {
    category: 'events',
    title: "Journaux d'événements",
    description: 'Erreurs et événements critiques des journaux Système et Application sur 7 jours.',
    findings: true,
    blocks: [
      { kind: 'table', path: 'events', columns: ['logged_at', 'level', 'log', 'source', 'event_id', 'message'], sort: { key: 'logged_at', desc: true }, empty: 'Aucune erreur sur la période.' }
    ]
  }
} satisfies Record<string, InventoryConfig>

export type InventoryId = keyof typeof inventories

function BlockView({ block, section }: { block: Block; section: Section }) {
  const data = section.data ?? {}
  if (block.kind === 'facts') {
    const value = block.path ? data[block.path] : data
    // Bloc absent sans échec de lecture : l'information n'existe pas ici.
    if (!value) return null
    return (
      <Panel title={fieldLabel(block.path ?? section.category)}>
        <Facts data={value as Row} keys={block.keys} />
      </Panel>
    )
  }
  const rows = data[block.path]
  if (block.kind === 'cards' && Array.isArray(rows)) {
    // Éléments actifs d'abord.
    const sorted = [...(rows as Row[])].sort((a, b) => Number(b.state === 'connected') - Number(a.state === 'connected'))
    return (
      <>
        {sorted.map((row, index) => (
          <Panel key={index} title={String(row.name ?? '')}>
            {row.description != null && <p className="muted-text -mt-2 mb-3 text-sm">{String(row.description)}</p>}
            <Facts data={row} keys={block.columns} />
          </Panel>
        ))}
      </>
    )
  }
  return (
    <Panel title={fieldLabel(block.path)} count={Array.isArray(rows) ? rows.length : undefined}>
      {Array.isArray(rows) ? (
        <DataTable rows={rows as Row[]} columns={block.columns} sort={block.kind === 'table' ? block.sort : undefined} empty={block.kind === 'table' && block.empty ? t(block.empty) : undefined} />
      ) : (
        <Empty>{t('Information indisponible sur ce poste.')}</Empty>
      )}
    </Panel>
  )
}

function CategoryFindings({ category, refreshKey }: { category: CategoryId; refreshKey: string }) {
  // Une nouvelle collecte remonte le composant : les constats la suivent.
  return <CategoryFindingsBody key={refreshKey} category={category} />
}

function CategoryFindingsBody({ category }: { category: CategoryId }) {
  const { findings, error } = useFindings([category])
  if (error) return <ErrorNote message={error} />
  if (!findings?.length) return null
  return (
    <Panel title={t('Constats')}>
      <FindingList findings={findings} />
    </Panel>
  )
}

export default function InventoryView({ id, isAdmin, children }: { id: InventoryId; isAdmin: boolean; children?: ReactNode }) {
  const config: InventoryConfig = inventories[id]
  const { section, loading, error, refresh } = useSection(config.category)
  // Seuls les échecs qui concernent cette page sont affichés.
  const scopes = new Set(config.blocks.map(block => block.path))
  const issues = (section?.issues ?? []).filter(
    issue => config.findings || scopes.has(issue.scope) || issue.scope === config.category
  )

  return (
    <div className="space-y-5 pb-24">
      <PageHeader title={t(config.title)} description={t(config.description)}>
        <RefreshButton loading={loading} onClick={refresh} at={section?.collected_at} />
      </PageHeader>
      {children}
      {error && <ErrorNote message={error} onRetry={refresh} />}
      {!section && loading && <Loading />}
      {section && (
        <>
          {config.findings && section.status !== 'failed' && <CategoryFindings category={config.category} refreshKey={section.collected_at} />}
          <Issues issues={issues} isAdmin={isAdmin} />
          {section.status !== 'failed' &&
            config.blocks.map(block => <BlockView key={`${block.kind}-${block.path}`} block={block} section={section} />)}
        </>
      )}
    </div>
  )
}
