import { Activity, BarChart3, Cpu, FileText, Gauge, Network, Package, Settings, Shield, SlidersHorizontal } from 'lucide-react'
import type { LucideIcon } from 'lucide-react'
import type { CategoryId } from './types'

export interface NavSection {
  id: string
  title: string
  icon: LucideIcon
  views: Array<{ id: ViewId; title: string }>
}

export type ViewId =
  | 'dashboard'
  | 'starter' | 'search' | 'updates' | 'installed'
  | 'hardware' | 'disks' | 'storage' | 'drivers'
  | 'adapters' | 'connections' | 'network_tools'
  | 'security' | 'accounts' | 'windows_update'
  | 'processes' | 'services' | 'events' | 'power'
  | 'cleanup' | 'tweaks' | 'startup' | 'tasks' | 'apps'
  | 'repair' | 'admin_tools'
  | 'reports' | 'history'
  | 'settings'

/** Titres en français : ce sont les clés de traduction, traduites au rendu. */
export const sections: NavSection[] = [
  { id: 'dashboard', title: 'Tableau de bord', icon: Gauge, views: [{ id: 'dashboard', title: 'Tableau de bord' }] },
  {
    id: 'software', title: 'Logiciels', icon: Package,
    views: [
      { id: 'starter', title: 'Starter Pack' },
      { id: 'search', title: 'Recherche' },
      { id: 'updates', title: 'Mises à jour' },
      { id: 'installed', title: 'Installés' }
    ]
  },
  {
    id: 'hardware', title: 'Matériel', icon: Cpu,
    views: [
      { id: 'hardware', title: 'Composants' },
      { id: 'disks', title: 'Disques et volumes' },
      { id: 'storage', title: 'Occupation' },
      { id: 'drivers', title: 'Pilotes' }
    ]
  },
  {
    id: 'network', title: 'Réseau', icon: Network,
    views: [
      { id: 'adapters', title: 'Interfaces' },
      { id: 'connections', title: 'Connexions' },
      { id: 'network_tools', title: 'Tests' }
    ]
  },
  {
    id: 'security', title: 'Sécurité', icon: Shield,
    views: [
      { id: 'security', title: 'État' },
      { id: 'windows_update', title: 'Windows Update' },
      { id: 'accounts', title: 'Comptes et stratégies' }
    ]
  },
  {
    id: 'performance', title: 'Performances', icon: BarChart3,
    views: [
      { id: 'processes', title: 'Processus' },
      { id: 'services', title: 'Services' },
      { id: 'events', title: 'Événements' },
      { id: 'power', title: 'Alimentation' }
    ]
  },
  {
    id: 'optimization', title: 'Optimisation', icon: SlidersHorizontal,
    views: [
      { id: 'cleanup', title: 'Nettoyage' },
      { id: 'tweaks', title: 'Réglages' },
      { id: 'startup', title: 'Démarrage' },
      { id: 'tasks', title: 'Tâches planifiées' },
      { id: 'apps', title: 'Apps Windows' }
    ]
  },
  {
    id: 'repair', title: 'Réparation', icon: Activity,
    views: [
      { id: 'repair', title: 'Réparations' },
      { id: 'admin_tools', title: 'Outils Windows' }
    ]
  },
  {
    id: 'reports', title: 'Rapports', icon: FileText,
    views: [
      { id: 'reports', title: 'Audit' },
      { id: 'history', title: 'Historique et restaurations' }
    ]
  },
  { id: 'settings', title: 'Paramètres', icon: Settings, views: [{ id: 'settings', title: 'Paramètres' }] }
]

export function sectionOf(view: ViewId): NavSection {
  return sections.find(section => section.views.some(item => item.id === view)) ?? sections[0]
}

/** Page à ouvrir pour traiter un constat. */
export const viewForCategory: Record<CategoryId, ViewId> = {
  system: 'windows_update',
  hardware: 'hardware',
  storage: 'disks',
  drivers: 'drivers',
  network: 'adapters',
  connections: 'connections',
  security: 'security',
  updates: 'windows_update',
  performance: 'processes',
  power: 'power',
  services: 'services',
  startup: 'startup',
  tasks: 'tasks',
  events: 'events',
  software: 'installed'
}
