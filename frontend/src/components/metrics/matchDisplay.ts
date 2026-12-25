import type { MatchListItem, PlayerStats } from '../../api/metrics'

const teams = new Map([
  ['attack', { label: 'Атака', css: 'is-attack', order: 0 }],
  ['defense', { label: 'Защита', css: 'is-defense', order: 1 }],
  ['blue', { label: 'Синие', css: 'is-defense', order: 0 }],
  ['red', { label: 'Красные', css: 'is-attack', order: 1 }],
  ['green', { label: 'Зелёные', css: 'is-green', order: 2 }],
])

export const teamLabel = (id: string | null) => id ? teams.get(id.toLowerCase())?.label ?? id : 'Не определён'
export const teamOrder = (id: string) => teams.get(id.toLowerCase())?.order ?? 3
export const teamClass = (id: string) => teams.get(id.toLowerCase())?.css ?? ''
export const matchLabel = (match: MatchListItem) => match.modeId === 'trigger' ? `Trigger · ${match.map}` : match.map

// The API's vehicleDestructions is inclusive. Older matches can lack the DRONE breakdown.
export function destroyedDrones(stats: PlayerStats) {
  return Math.min(stats.vehicleDestructions, stats.vehicleKillsByType?.DRONE ?? 0)
}

export function destroyedVehicles(stats: PlayerStats) {
  return stats.vehicleDestructions - destroyedDrones(stats)
}

export function matchOutcome(match: MatchListItem) {
  if (match.teamWon === true) return { label: 'Победа', className: 'is-won' }
  if (match.teamWon === false) return { label: 'Поражение', className: 'is-lost' }
  const draw = match.modeId === 'trigger' && match.status === 'completed' && !match.winningTeam
  const label = match.endReason === 'cancelled' ? 'Отменён' : draw ? 'Ничья' : 'Без итога'
  return { label, className: 'is-unknown' }
}

export function objectiveTime(ms?: number | null) {
  if (ms == null) return '—'
  if (ms > 0 && ms < 1000) return '< 1 с'
  const seconds = Math.floor(ms / 1000)
  return `${Math.floor(seconds / 60)} мин ${seconds % 60} с`
}
