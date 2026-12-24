import { Download, Moon, Search, Sun, Upload } from 'lucide-react'
import { t } from '../i18n'
import type { NavSection, ViewId } from '../navigation'

interface HeaderProps {
  section: NavSection
  view: ViewId
  onNavigate: (view: ViewId) => void
  darkMode: boolean
  onToggleTheme: () => void
  onOpenCommand: () => void
  /** Import et export du panier, utiles seulement dans la section Logiciels. */
  cartActions?: { onExport: () => void; onImport: () => void }
}

export default function Header({ section, view, onNavigate, darkMode, onToggleTheme, onOpenCommand, cartActions }: HeaderProps) {
  return (
    <header className="z-30 flex h-14 shrink-0 items-center gap-4 border-b border-slate-200 bg-white px-4 dark:border-white/10 dark:bg-graphite sm:px-6 lg:px-8">
      <nav aria-label={t(section.title)} className="flex h-full min-w-0 flex-1 gap-5 overflow-x-auto">
        {section.views.length > 1 &&
          section.views.map(item => (
            <button
              key={item.id}
              onClick={() => onNavigate(item.id)}
              aria-current={item.id === view ? 'page' : undefined}
              type="button"
              className={`h-full shrink-0 border-b-2 px-0.5 text-sm transition-colors ${
                item.id === view
                  ? 'border-accent-dark font-semibold text-slate-950 dark:border-accent dark:text-white'
                  : 'border-transparent font-medium text-slate-600 hover:text-slate-950 dark:text-slate-400 dark:hover:text-white'
              }`}
            >
              {t(item.title)}
            </button>
          ))}
      </nav>
      <div className="flex shrink-0 items-center gap-2">
        <button onClick={onOpenCommand} className="btn-secondary px-3 py-1.5 font-medium" type="button">
          <Search className="h-4 w-4" aria-hidden />
          <span className="max-md:sr-only">{t('Rechercher')}</span>
          <kbd className="command-key max-md:hidden">Ctrl K</kbd>
        </button>
        {cartActions && (
          <>
            <button onClick={cartActions.onExport} className="icon-button" title={t('Exporter le panier')} aria-label={t('Exporter le panier')} type="button">
              <Download className="h-4 w-4" aria-hidden />
            </button>
            <button onClick={cartActions.onImport} className="icon-button" title={t('Importer une configuration')} aria-label={t('Importer une configuration')} type="button">
              <Upload className="h-4 w-4" aria-hidden />
            </button>
          </>
        )}
        <button onClick={onToggleTheme} className="icon-button" title={t('Changer de thème')} aria-label={t('Changer de thème')} type="button">
          {darkMode ? <Sun className="h-4 w-4" aria-hidden /> : <Moon className="h-4 w-4" aria-hidden />}
        </button>
      </div>
    </header>
  )
}
