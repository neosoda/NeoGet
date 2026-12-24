import { getLang, isEnumField, t, valueLabel } from '../i18n'

const locale = () => (getLang() === 'fr' ? 'fr-FR' : 'en-GB')

export function formatNumber(value: number, digits = 1): string {
  return value.toLocaleString(locale(), { maximumFractionDigits: digits })
}

export function formatBytes(bytes: number): string {
  const units = getLang() === 'fr' ? ['o', 'Ko', 'Mo', 'Go', 'To'] : ['B', 'KB', 'MB', 'GB', 'TB']
  if (!Number.isFinite(bytes) || bytes <= 0) return `0 ${units[0]}`
  let value = bytes
  let unit = 0
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024
    unit += 1
  }
  return `${formatNumber(value, unit === 0 ? 0 : 1)} ${units[unit]}`
}

export function formatDate(iso: string): string {
  const date = new Date(iso)
  if (Number.isNaN(date.getTime())) return iso
  return date.toLocaleString(locale(), {
    day: '2-digit',
    month: '2-digit',
    year: 'numeric',
    hour: '2-digit',
    minute: '2-digit'
  })
}

export function formatDuration(secs: number): string {
  const days = Math.floor(secs / 86400)
  const hours = Math.floor((secs % 86400) / 3600)
  const minutes = Math.floor((secs % 3600) / 60)
  if (days > 0) return t('{days} j {hours} h', { days, hours })
  return t('{hours} h {minutes} min', { hours, minutes })
}

/**
 * Met en forme une valeur d'après le suffixe de sa clé (même convention que le
 * moteur de rapports). `null` signifie « indisponible », jamais zéro.
 */
export function formatValue(key: string, value: unknown): string {
  if (value === null || value === undefined) return t('Indisponible')
  if (typeof value === 'boolean') return value ? t('Oui') : t('Non')
  if (typeof value === 'number') {
    if (key.endsWith('_bytes_per_sec')) return `${formatBytes(value)}/s`
    if (key.endsWith('_bytes')) return formatBytes(value)
    if (key.endsWith('_percent')) return `${formatNumber(value)} %`
    if (key.endsWith('_celsius')) return `${formatNumber(value)} °C`
    if (key.endsWith('_mhz')) return `${formatNumber(value)} MHz`
    if (key.endsWith('_mts')) return `${formatNumber(value)} MT/s`
    if (key.endsWith('_mbps')) return `${formatNumber(value)} Mbit/s`
    if (key.endsWith('_mwh')) return `${formatNumber(value)} mWh`
    if (key.endsWith('_hz')) return `${formatNumber(value)} Hz`
    if (key.endsWith('_ms')) return `${formatNumber(value)} ms`
    if (key.endsWith('_secs')) return formatDuration(value)
    return String(value)
  }
  if (Array.isArray(value)) return value.length ? value.map(item => formatValue(key, item)).join(', ') : '—'
  const text = String(value)
  if (key.endsWith('_at')) return formatDate(text)
  if (key === 'driver_date') return new Date(text).toLocaleDateString(locale())
  return isEnumField(key) ? valueLabel(text) : text
}

export function riskLabel(risk: string): string {
  switch (risk) {
    case 'low':
      return t('Risque faible')
    case 'medium':
      return t('Risque modéré')
    case 'high':
      return t('Risque élevé')
    default:
      return risk
  }
}

export function riskBadgeClass(risk: string): string {
  switch (risk) {
    case 'low':
      return 'badge-success'
    case 'medium':
      return 'badge-warning'
    default:
      return 'badge-error'
  }
}
