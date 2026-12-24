import { useEffect, useState } from 'react'
import { invoke } from '@tauri-apps/api/core'
import { ExternalLink } from 'lucide-react'
import { errorText, fieldLabel, t } from '../i18n'
import { openAdminTool } from '../utils/adminTools'
import { ErrorNote, Loading, PageHeader } from './ui'

export default function AdminToolsView() {
  const [tools, setTools] = useState<string[] | null>(null)
  const [error, setError] = useState<string | null>(null)

  useEffect(() => {
    invoke<string[]>('list_admin_tools').then(setTools, e => setError(errorText(e)))
  }, [])

  return (
    <div className="space-y-5 pb-24">
      <PageHeader title={t('Outils Windows')} description={t("Consoles d'administration présentes sur cette édition de Windows.")} />
      {error && <ErrorNote message={error} />}
      {!tools && !error && <Loading />}
      <ul className="surface-strong grid p-2 sm:grid-cols-2 xl:grid-cols-3">
        {tools?.map(id => (
          <li key={id}>
            <button onClick={() => openAdminTool(id)} type="button" className="group flex w-full items-center justify-between gap-3 rounded-md px-3 py-2.5 text-left text-sm font-medium hover:bg-slate-100 dark:hover:bg-white/[0.06]">
              {fieldLabel(`tool_${id}`)}
              <ExternalLink className="h-3.5 w-3.5 shrink-0 text-slate-400" aria-hidden />
            </button>
          </li>
        ))}
      </ul>
    </div>
  )
}
