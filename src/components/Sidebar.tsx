import { Package, Shield, ShieldCheck } from 'lucide-react'
import { sections, type ViewId } from '../navigation'
import { relaunchAsAdmin } from './ui'
import { t } from '../i18n'

export default function Sidebar({ active, onNavigate, isAdmin }: { active: string; onNavigate: (view: ViewId) => void; isAdmin: boolean }) {
  return (
    <aside className="flex w-16 shrink-0 flex-col border-r border-slate-200 bg-white dark:border-white/10 dark:bg-graphite lg:w-56">
      <div className="flex h-14 items-center gap-2.5 px-5 max-lg:justify-center max-lg:px-0">
        <Package className="h-5 w-5 shrink-0 text-accent-dark dark:text-accent" aria-hidden />
        <span className="font-heading text-lg font-bold max-lg:sr-only">NeoGet</span>
      </div>
      <nav aria-label={t('Navigation principale')} className="flex-1 space-y-0.5 overflow-y-auto px-2.5 py-2">
        {sections.map(section => {
          const Icon = section.icon
          const current = section.id === active
          return (
            <button
              key={section.id}
              onClick={() => onNavigate(section.views[0].id)}
              aria-current={current ? 'page' : undefined}
              title={t(section.title)}
              type="button"
              className={`flex w-full items-center gap-3 rounded-md px-3 py-2 text-left text-sm transition-colors max-lg:justify-center max-lg:px-0 ${
                current
                  ? 'bg-accent/15 font-semibold text-slate-950 dark:text-white'
                  : 'font-medium text-slate-600 hover:bg-slate-100 hover:text-slate-950 dark:text-slate-400 dark:hover:bg-white/[0.06] dark:hover:text-white'
              }`}
            >
              <Icon className={`h-[18px] w-[18px] shrink-0 ${current ? 'text-accent-dark dark:text-accent' : ''}`} aria-hidden />
              <span className="truncate max-lg:sr-only">{t(section.title)}</span>
            </button>
          )
        })}
      </nav>
      <div className="border-t border-slate-200 p-2.5 dark:border-white/10">
        {isAdmin ? (
          <p className="flex items-center gap-3 px-3 py-2 text-sm max-lg:justify-center max-lg:px-0" title={t('Mode administrateur actif')}>
            <ShieldCheck className="h-[18px] w-[18px] shrink-0 text-emerald-700 dark:text-success" aria-hidden />
            <span className="max-lg:sr-only">{t('Administrateur')}</span>
          </p>
        ) : (
          <button onClick={relaunchAsAdmin} type="button" title={t('Relancer en administrateur')} className="flex w-full items-center gap-3 rounded-md px-3 py-2 text-left text-sm hover:bg-slate-100 dark:hover:bg-white/[0.06] max-lg:justify-center max-lg:px-0">
            <Shield className="h-[18px] w-[18px] shrink-0 text-amber-700 dark:text-warning" aria-hidden />
            <span className="max-lg:sr-only">
              {t('Droits standard')}
              <span className="muted-text block text-xs">{t('Relancer en administrateur')}</span>
            </span>
          </button>
        )}
      </div>
    </aside>
  )
}
