export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return '0 o'
  const units = ['o', 'Ko', 'Mo', 'Go', 'To']
  let value = bytes
  let unit = 0
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024
    unit += 1
  }
  return `${unit === 0 ? value : value.toFixed(1)} ${units[unit]}`
}

export function formatDate(iso: string): string {
  const date = new Date(iso)
  if (Number.isNaN(date.getTime())) return iso
  return date.toLocaleString('fr-FR', {
    day: '2-digit',
    month: '2-digit',
    year: 'numeric',
    hour: '2-digit',
    minute: '2-digit'
  })
}

export function riskLabel(risk: string): string {
  switch (risk) {
    case 'low':
      return 'Risque faible'
    case 'medium':
      return 'Risque modéré'
    case 'high':
      return 'Risque élevé'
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
