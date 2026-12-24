import { useCallback, useEffect, useRef, useState } from 'react'
import { invoke } from '@tauri-apps/api/core'
import type { CategoryId, Finding, Section } from '../types'
import { errorText } from '../i18n'

/** Lit une section du poste. Le cache et la concurrence sont gérés côté Rust. */
export function useSection(category: CategoryId, refreshMs?: number) {
  const [section, setSection] = useState<Section | null>(null)
  const [loading, setLoading] = useState(true)
  const [error, setError] = useState<string | null>(null)
  const request = useRef(0)

  const load = useCallback(
    async (refresh: boolean) => {
      const id = ++request.current
      setLoading(true)
      try {
        const next = await invoke<Section>('collect_section', { category, refresh })
        if (id !== request.current) return
        setSection(next)
        setError(null)
      } catch (e) {
        if (id === request.current) setError(errorText(e))
      } finally {
        if (id === request.current) setLoading(false)
      }
    },
    [category]
  )

  useEffect(() => {
    setSection(null)
    void load(false)
    return () => {
      request.current += 1
    }
  }, [load])

  // Rafraîchissement seulement quand la fenêtre est visible, et jamais avant
  // la fin de la lecture précédente.
  useEffect(() => {
    if (!refreshMs || loading) return
    const timer = window.setInterval(() => {
      if (!document.hidden) void load(true)
    }, refreshMs)
    return () => window.clearInterval(timer)
  }, [refreshMs, loading, load, section])

  return { section, loading, error, refresh: () => load(true), reload: () => load(false) }
}

export function useFindings(categories: CategoryId[]) {
  const [findings, setFindings] = useState<Finding[] | null>(null)
  const [loading, setLoading] = useState(true)
  const [error, setError] = useState<string | null>(null)
  const key = categories.join(',')

  const load = useCallback(
    async (refresh: boolean) => {
      setLoading(true)
      try {
        setFindings(await invoke<Finding[]>('get_findings', { categories: key.split(','), refresh }))
        setError(null)
      } catch (e) {
        setError(errorText(e))
      } finally {
        setLoading(false)
      }
    },
    [key]
  )

  useEffect(() => {
    void load(false)
  }, [load])

  return { findings, loading, error, refresh: () => load(true) }
}
