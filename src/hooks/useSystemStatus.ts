import { useCallback, useEffect, useState } from 'react'
import { invoke } from '@tauri-apps/api/core'

export function useSystemStatus() {
  // `null` tant que l'information n'a pas été lue.
  const [wingetInstalled, setWingetInstalled] = useState<boolean | null>(null)
  const [isAdmin, setIsAdmin] = useState(false)

  const checkWinget = useCallback(async () => {
    try {
      setWingetInstalled(await invoke<boolean>('check_winget'))
    } catch (e) {
      console.error('WinGet :', e)
      setWingetInstalled(null)
    }
  }, [])

  useEffect(() => {
    invoke<boolean>('is_admin').then(setIsAdmin, e => console.error('is_admin :', e))
    void checkWinget()
  }, [checkWinget])

  return { wingetInstalled, isAdmin, checkWinget }
}
