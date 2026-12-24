import { invoke } from '@tauri-apps/api/core'
import { showToast } from '../components/ToastContainer'
import { errorText } from '../i18n'

/** Ouvre une console Windows désignée par un identifiant fixe du backend. */
export async function openAdminTool(id: string) {
  try {
    await invoke('open_admin_tool', { id })
  } catch (e) {
    showToast(errorText(e), 'error')
  }
}
