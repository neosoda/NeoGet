import { useSyncExternalStore } from 'react'
import english from './en.json'
import labels from './labels.json'

export type Lang = 'fr' | 'en'
export type Params = Record<string, string | number>

const STORAGE_KEY = 'neoget-lang'
const catalog = english as Record<string, string>
const fields = labels.fields as Record<string, string>
const values = labels.values as Record<string, string>
const enums = new Set<string>(labels.enums)

/** Français si Windows est en français, anglais pour toute autre langue. */
export function systemLang(): Lang {
  return navigator.language.toLowerCase().startsWith('fr') ? 'fr' : 'en'
}

function storedLang(): Lang | null {
  const value = localStorage.getItem(STORAGE_KEY)
  return value === 'fr' || value === 'en' ? value : null
}

let current: Lang = storedLang() ?? systemLang()
const listeners = new Set<() => void>()
document.documentElement.lang = current

export function getLang(): Lang {
  return current
}

/** `null` rétablit la langue du système. */
export function setLang(lang: Lang | null): void {
  if (lang) localStorage.setItem(STORAGE_KEY, lang)
  else localStorage.removeItem(STORAGE_KEY)
  current = lang ?? systemLang()
  document.documentElement.lang = current
  listeners.forEach(listener => listener())
}

export function isSystemLang(): boolean {
  return storedLang() === null
}

export function useLang(): Lang {
  return useSyncExternalStore(
    listener => {
      listeners.add(listener)
      return () => listeners.delete(listener)
    },
    () => current
  )
}

/** Traduit un texte source français ; `{nom}` est remplacé par `params.nom`. */
export function t(text: string, params?: Params): string {
  const template = current === 'fr' ? text : (catalog[text] ?? text)
  if (!params) return template
  return template.replace(/\{(\w+)\}/g, (match, key: string) =>
    key in params ? String(params[key]) : match
  )
}

/** Libellé d'un champ technique renvoyé par un collecteur. */
export function fieldLabel(key: string): string {
  const label = fields[key]
  return label ? t(label) : key.replace(/_/g, ' ')
}

/** Libellé d'une valeur codée (`healthy`, `connected`…). */
export function valueLabel(value: string): string {
  const label = values[value]
  return label ? t(label) : value
}

export function isEnumField(key: string): boolean {
  return enums.has(key)
}

/** Erreur du backend dans la langue de l'interface ; la sortie d'un outil reste brute. */
export function errorText(error: unknown): string {
  const text = error instanceof Error ? error.message : String(error)
  if (current === 'fr') return text
  const failure = /^Échec de .+? \(code (-?\d+)\) : ([\s\S]*)$/i.exec(text)
  if (failure) return t("Échec de l'opération (code {code}) : {detail}", { code: failure[1], detail: failure[2] })
  const timeout = /^Timeout de (\d+) secondes/.exec(text)
  if (timeout) return t('Délai de {secs} secondes dépassé.', { secs: timeout[1] })
  return t(text)
}
