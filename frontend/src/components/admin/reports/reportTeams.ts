export interface ReportTeamPresentation {
  color: string
  label: string
}

const TEAMS: Record<string, ReportTeamPresentation> = {
  red: { color: '#FF5555', label: 'Красные' },
  svo_tr_red: { color: '#FF5555', label: 'Красные' },
  'красные': { color: '#FF5555', label: 'Красные' },
  blue: { color: '#5555FF', label: 'Синие' },
  svo_tr_blue: { color: '#5555FF', label: 'Синие' },
  'синие': { color: '#5555FF', label: 'Синие' },
  green: { color: '#55FF55', label: 'Зелёные' },
  svo_tr_green: { color: '#55FF55', label: 'Зелёные' },
  'зелёные': { color: '#55FF55', label: 'Зелёные' },
  yellow: { color: '#FFFF55', label: 'Жёлтые' },
  'жёлтые': { color: '#FFFF55', label: 'Жёлтые' },
  attack: { color: '#FF5555', label: 'Атака' },
  svo_attack: { color: '#FF5555', label: 'Атака' },
  'атака': { color: '#FF5555', label: 'Атака' },
  defense: { color: '#5555FF', label: 'Оборона' },
  defence: { color: '#5555FF', label: 'Оборона' },
  svo_defense: { color: '#5555FF', label: 'Оборона' },
  svo_defence: { color: '#5555FF', label: 'Оборона' },
  'оборона': { color: '#5555FF', label: 'Оборона' },
  'защита': { color: '#5555FF', label: 'Оборона' },
  spectators: { color: '#AAAAAA', label: 'Наблюдатели' },
  svo_spectator: { color: '#AAAAAA', label: 'Наблюдатели' },
  observers: { color: '#AAAAAA', label: 'Наблюдатели' },
  svoex_observers: { color: '#AAAAAA', label: 'Наблюдатели' },
  'наблюдатели': { color: '#AAAAAA', label: 'Наблюдатели' },
  'зрители': { color: '#AAAAAA', label: 'Наблюдатели' },
}

export function getReportTeamPresentation(team: string | null): ReportTeamPresentation {
  const normalized = team?.trim().toLowerCase() ?? ''
  if (!normalized) return { color: '#AAAAAA', label: 'Без команды' }
  return TEAMS[normalized] ?? { color: '#FFFFFF', label: team!.trim() }
}
