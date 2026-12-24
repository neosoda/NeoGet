import { useState } from 'react'
import { invoke } from '@tauri-apps/api/core'
import { errorText, t } from '../i18n'
import { useSection } from '../hooks/useSection'
import type { Row } from '../types'
import { showToast } from './ToastContainer'
import { DataTable, ErrorNote, Facts, Issues, Loading, PageHeader, Panel, RefreshButton } from './ui'

export default function PowerView({ isAdmin }: { isAdmin: boolean }) {
  const { section, loading, error, refresh } = useSection('power')
  const [busy, setBusy] = useState(false)
  const data = section?.data

  const activate = async (plan: Row) => {
    setBusy(true)
    try {
      await invoke('set_power_plan', { planId: plan.plan_id })
      showToast(t('Mode « {name} » activé.', { name: String(plan.name) }), 'success')
      await refresh()
    } catch (e) {
      showToast(errorText(e), 'error')
    } finally {
      setBusy(false)
    }
  }

  return (
    <div className="space-y-5 pb-24">
      <PageHeader title={t('Alimentation')} description={t("Modes de gestion de l'alimentation. Le mode précédent reste disponible dans la liste.")}>
        <RefreshButton loading={loading} onClick={refresh} />
      </PageHeader>
      {error && <ErrorNote message={error} onRetry={refresh} />}
      {!section && loading && <Loading />}
      {section && <Issues issues={section.issues} isAdmin={isAdmin} />}
      {data && (
        <>
          <Panel title={t("Modes d'alimentation")}>
            <DataTable
              rows={(data.plans ?? []) as Row[]}
              columns={['name', 'active']}
              actions={plan =>
                plan.active ? null : (
                  <button onClick={() => activate(plan)} disabled={busy} className="btn-secondary" type="button">{t('Activer')}</button>
                )
              }
            />
          </Panel>
          <Panel title={t('Veille')}>
            <Facts data={data} keys={['hibernation_enabled', 'fast_startup']} />
          </Panel>
        </>
      )}
    </div>
  )
}
