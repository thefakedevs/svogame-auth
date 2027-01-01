import type {
  AdminReportsDataSource,
  ReportCheckView,
  ReportDetailView,
  ReportHistoryEntryView,
  ReportHistorySection,
  ReportHistorySourceStatus,
  ReportListFilters,
  ReportListItemView,
  ReportParticipantHistoryView,
  ReportParticipantRole,
  ReportParticipantView,
  ReportPunishmentView,
} from './reports.js'
import { createDemoSceneUrl } from '../components/admin/reports/reportDemoScenes.js'

export interface FixtureReport {
  id: string
  createdAt: string
  updatedAt?: string | null
  reason: string
  matchId: string
  recordTick: number | null
  map: string
  mode: string
  reporter: ReportParticipantView
  reported: ReportParticipantView
  flashback: ReportDetailView['flashback']
}

function demoImage(label: string, color: string) {
  const seed = Array.from(`${label}:${color}`).reduce((value, char) => value + char.charCodeAt(0), 0)
  return createDemoSceneUrl(seed, label)
}

function fixtureCheck(
  role: ReportParticipantRole,
  status: ReportCheckView['status'],
  playerUuid: string,
  checkId: string | null,
  message: string | null = null,
  statuses: {
    deliveryStatus?: string
    materialsStatus?: string
    littlemiceStatus?: string | null
  } = {},
): ReportCheckView {
  const base = {
    role,
    playerUuid,
    message,
    littlemiceUrl: checkId ? `/api/admin/littlemice/checks/${encodeURIComponent(checkId)}` : null,
    ...statuses,
  }
  if (status === 'NOT_REQUESTED' || status === 'BUSY' || status === 'UNAVAILABLE' || status === 'DETAIL_REQUIRED') {
    return { ...base, status, checkId: null, littlemiceUrl: null }
  }
  return { ...base, status, checkId }
}

function historySection<T>(
  items: T[] = [],
  status: ReportHistorySourceStatus = 'ok',
  message: string | null = null,
): ReportHistorySection<T> {
  return { status, items: status === 'ok' ? items : [], message }
}

function emptyHistory(role: ReportParticipantRole, playerUuid: string): ReportParticipantHistoryView {
  return {
    player: { role, playerUuid },
    reports: historySection(),
    siteRestrictions: historySection(),
    libertyBans: historySection([], 'unconfigured', 'Демо: LibertyBans не настроен.'),
  }
}

const longReason = 'Игрок после повторного teamkill продолжил блокировать выход союзников.\n'
  + 'В жалобе сохранены все подробности: последовательность событий, возможные свидетели и просьба проверить оба клиента.\n'
  + 'Эта строка намеренно длинная, чтобы проверить отображение причины без обрезки в карточке репорта.'

const reporterUuid1 = '00000000-0000-4000-8000-000000000101'
const reportedUuid1 = '00000000-0000-4000-8000-000000000102'
const reporterUuid2 = '00000000-0000-4000-8000-000000000201'
const reportedUuid2 = '00000000-0000-4000-8000-000000000202'
const reporterUuid3 = '00000000-0000-4000-8000-000000000301'
const reportedUuid3 = '00000000-0000-4000-8000-000000000302'
const reporterUuid4 = '00000000-0000-4000-8000-000000000401'
const reportedUuid4 = '00000000-0000-4000-8000-000000000402'

const DEMO_PAIRS = [
  ['LexMorning', 'StoneBrain'],
  ['MiraCraft', 'RedstoneFox'],
  ['NovoPlayer', 'GrieferX'],
  ['AstraMine', 'BlockBandit'],
  ['KotVasya', 'EnderDrag'],
  ['LinaBuild', 'TNTMaster'],
  ['MaxPower', 'CreeperFace'],
  ['AlisaGamer', 'Herobrine'],
] as const

const DEMO_MAPS = [
  ['Деревня', 'Командный бой'],
  ['Цитадель', 'CTF'],
  ['Пустошь', 'Выживание'],
  ['Ночной форпост', 'Командный бой'],
  ['Каньон', 'Гонка'],
  ['Снежный пик', 'CTF'],
] as const

const DEMO_REASONS = [
  'Использование запрещённого программного обеспечения и чит-модов.',
  'Повторный тимкилл после предупреждения.',
  'Блокировка выхода союзников и гриферство базы.',
  'Подозрение на speedhack при перемещении между точками.',
  'Оскорбления и провокации в общем чате.',
  'Использование багов дублирования предметов.',
  'Неспортивное поведение и подстава своей команды.',
  'Возможный xray для поиска алмазов и древних руин.',
] as const

const DEMO_STATUS_PAIRS: Array<{
  reporter: ReportCheckView['status']
  reported: ReportCheckView['status']
  replay: ReportDetailView['flashback']['status']
}> = [
  { reporter: 'PASSED', reported: 'PASSED', replay: 'READY' },
  { reporter: 'PENDING', reported: 'PASSED', replay: 'PROCESSING' },
  { reporter: 'BUSY', reported: 'PASSED', replay: 'WAITING_FOR_MATCH_END' },
  { reporter: 'ERROR', reported: 'PENDING', replay: 'ERROR' },
  { reporter: 'PASSED', reported: 'NOT_REQUESTED', replay: 'UNAVAILABLE' },
  { reporter: 'PASSED', reported: 'PASSED', replay: 'READY' },
  { reporter: 'UNAVAILABLE', reported: 'ERROR', replay: 'PROCESSING' },
]

function demoUuid(prefix: string, index: number) {
  const numericPrefix = Number.parseInt(prefix, 16)
  const variedPrefix = Number.isFinite(numericPrefix)
    ? (numericPrefix + index).toString(16).padStart(8, '0').slice(-8)
    : prefix
  return `${variedPrefix}-0000-4000-8000-${String(index).padStart(12, '0')}`
}

function hoursAgo(hours: number) {
  return new Date(Date.now() - hours * 3_600_000).toISOString()
}

function demoParticipant(
  role: ReportParticipantRole,
  index: number,
  uuid: string,
  nickname: string,
  team: string,
  status: ReportCheckView['status'],
  seed: number,
): ReportParticipantView {
  const checkId = status === 'BUSY' || status === 'NOT_REQUESTED' || status === 'UNAVAILABLE'
    ? null
    : demoUuid('30000000', index * 2 + (role === 'REPORTER' ? 1 : 2))
  const rawStatuses = status === 'PENDING'
    ? { deliveryStatus: 'ACCEPTED', materialsStatus: 'PENDING', littlemiceStatus: 'pending' }
    : status === 'BUSY'
      ? { deliveryStatus: 'BUSY', materialsStatus: 'UNAVAILABLE', littlemiceStatus: null }
      : index % 6 === 5 && status === 'PASSED'
        ? { deliveryStatus: 'ACCEPTED', materialsStatus: 'FAILED', littlemiceStatus: 'passed' }
        : {}
  const hasMaterials = status !== 'BUSY' && status !== 'NOT_REQUESTED' && status !== 'UNAVAILABLE'

  return {
    participantId: `participant-${role.toLowerCase()}-${index}`,
    role,
    nickname,
    avatarUrl: index % 4 === 0 ? null : demoImage(nickname, '#f7a41d'),
    playerUuid: uuid,
    siteAccountId: index % 5 === 0 ? null : `site-account-${index}`,
    team,
    screenshotUrl: hasMaterials ? createDemoSceneUrl(seed, `${nickname} · доказательство`) : null,
    screenshot2Url: hasMaterials && index % 3 === 0 ? createDemoSceneUrl(seed + 1, `${nickname} · второй кадр`) : null,
    check: fixtureCheck(
      role,
      status,
      uuid,
      checkId,
      status === 'ERROR' ? 'Демо-ошибка получения материалов.' : null,
      rawStatuses,
    ),
  }
}

function createAdditionalFixtureReports(count: number): FixtureReport[] {
  return Array.from({ length: count }, (_, offset) => {
    const index = offset + 5
    const [reporterName, reportedName] = DEMO_PAIRS[offset % DEMO_PAIRS.length]
    const [map, mode] = DEMO_MAPS[offset % DEMO_MAPS.length]
    const statuses = DEMO_STATUS_PAIRS[offset % DEMO_STATUS_PAIRS.length]
    const reporterUuid = demoUuid('11000000', index * 2 + 1)
    const reportedUuid = demoUuid('11000000', index * 2 + 2)
    const replay = statuses.replay

    return {
      id: demoUuid('10000000', index),
      createdAt: hoursAgo(index * 7),
      reason: DEMO_REASONS[offset % DEMO_REASONS.length]
        + (offset % 4 === 0 ? '\nДобавлены подробности последовательности событий и просьба проверить оба клиента.' : ''),
      matchId: demoUuid('20000000', index),
      recordTick: index % 7 === 0 ? null : 12_000 + index * 37,
      map,
      mode,
      reporter: demoParticipant('REPORTER', index, reporterUuid, reporterName, 'Синие', statuses.reporter, index * 2),
      reported: demoParticipant('REPORTED', index, reportedUuid, reportedName, 'Красные', statuses.reported, index * 2 + 1),
      flashback: {
        status: replay,
        message: replay === 'ERROR' ? 'Демо-ошибка подготовки реплея.' : null,
        fileName: null,
        sizeBytes: replay === 'READY' ? 1_500_000 + index * 7_919 : null,
      },
    }
  })
}

function demoHistoryReports(role: ReportParticipantRole, seed: number, count = 12): ReportHistoryEntryView[] {
  return Array.from({ length: count }, (_, index) => {
    const id = demoUuid('40000000', seed * 20 + index + 1)
    return {
      id,
      reportId: id,
      createdAt: hoursAgo(seed + index * 5),
      role: index % 2 === 0 ? role : role === 'REPORTER' ? 'REPORTED' : 'REPORTER',
      reason: `Предыдущая жалоба ${index + 1}: разбор игрового эпизода и действия участника.`,
      matchId: demoUuid('50000000', seed * 20 + index + 1),
      map: DEMO_MAPS[index % DEMO_MAPS.length][0],
      mode: DEMO_MAPS[index % DEMO_MAPS.length][1],
      otherPlayerUuid: demoUuid('60000000', seed * 20 + index + 1),
      otherPlayerName: `Player${seed + index}`,
    }
  })
}

function demoPunishments(seed: number, count: number, prefix: string): ReportPunishmentView[] {
  return Array.from({ length: count }, (_, index) => {
    const active = index < 2
    return {
      id: `${prefix}-${seed}-${index}`,
      title: `${prefix} ${index + 1}`,
      reason: active ? 'Действующее демонстрационное ограничение.' : 'Завершённое демонстрационное наказание.',
      createdAt: hoursAgo(24 + index * 12),
      expiresAt: active ? hoursAgo(-24 * 30) : hoursAgo(12),
      isActive: active,
      state: active ? 'active' : index % 2 === 0 ? 'revoked' : 'expired',
      revokedAt: active ? null : hoursAgo(6),
      revocationReason: active ? null : 'Срок завершён или ограничение снято администратором.',
    }
  })
}

function longHistory(role: ReportParticipantRole, playerUuid: string, seed: number): ReportParticipantHistoryView {
  return {
    player: { role, playerUuid },
    reports: historySection(demoHistoryReports(role, seed)),
    libertyBans: historySection(demoPunishments(seed, 8, 'LibertyBans')),
    siteRestrictions: historySection(demoPunishments(seed + 1, 5, 'Ограничение')),
  }
}

export const fixtureReports: FixtureReport[] = [
  {
    id: 'report-long-reason',
    createdAt: '2027-01-01T10:15:00.000Z',
    reason: longReason,
    matchId: 'match-demo-001',
    recordTick: 12052,
    map: 'Деревня',
    mode: 'Командный бой',
    reporter: {
      participantId: 'participant-reporter-1',
      role: 'REPORTER',
      nickname: 'DemoAuthor',
      avatarUrl: null,
      playerUuid: reporterUuid1,
      siteAccountId: 'site-account-1001',
      team: 'Синие',
      screenshotUrl: demoImage('Демо-скриншот автора', '#f7a41d'),
      check: fixtureCheck('REPORTER', 'PASSED', reporterUuid1, 'check-reporter-1'),
    },
    reported: {
      participantId: 'participant-reported-1',
      role: 'REPORTED',
      nickname: 'DemoTarget',
      avatarUrl: demoImage('DT', '#48817f'),
      playerUuid: reportedUuid1,
      siteAccountId: 'site-account-1002',
      team: 'Красные',
      screenshotUrl: demoImage('Демо-скриншот цели', '#ed4245'),
      check: fixtureCheck('REPORTED', 'PASSED', reportedUuid1, 'check-reported-1'),
    },
    flashback: { status: 'READY', message: null, fileName: 'flashback-demo-ready.zip' },
  },
  {
    id: 'report-check-unavailable',
    createdAt: '2027-01-01T11:20:00.000Z',
    reason: 'Проверяем состояния ACCEPTED и BUSY и независимые статусы источников истории.',
    matchId: 'match-demo-002',
    recordTick: 12100,
    map: 'Пустошь',
    mode: 'CTF',
    reporter: {
      participantId: 'participant-reporter-2',
      role: 'REPORTER',
      nickname: 'DemoAccepted',
      avatarUrl: demoImage('DA', '#f7a41d'),
      playerUuid: reporterUuid2,
      siteAccountId: 'site-account-2001',
      team: 'Зелёные',
      screenshotUrl: null,
      check: fixtureCheck(
        'REPORTER',
        'ACCEPTED',
        reporterUuid2,
        'check-accepted-2',
        'Контроллер принял запрос; результат проверки ещё не получен.',
        { deliveryStatus: 'ACCEPTED', materialsStatus: 'PENDING', littlemiceStatus: null },
      ),
    },
    reported: {
      participantId: 'participant-reported-2',
      role: 'REPORTED',
      nickname: 'DemoBusy',
      avatarUrl: null,
      playerUuid: reportedUuid2,
      siteAccountId: 'site-account-2002',
      team: 'Жёлтые',
      screenshotUrl: demoImage('Демо: клиент занят', '#ed4245'),
      check: fixtureCheck(
        'REPORTED',
        'BUSY',
        reportedUuid2,
        null,
        'BUSY: идентификатор проверки не выдан.',
        { deliveryStatus: 'BUSY', materialsStatus: 'UNAVAILABLE', littlemiceStatus: null },
      ),
    },
    flashback: { status: 'PROCESSING', message: null, fileName: null },
  },
  {
    id: 'report-waiting',
    createdAt: '2027-01-01T12:25:00.000Z',
    reason: 'Ошибка после выдачи ID не должна скрывать ссылку именно на проверку этого участника.',
    matchId: 'match-demo-003',
    recordTick: 12200,
    map: 'Цитадель',
    mode: 'Командный бой',
    reporter: {
      participantId: 'participant-reporter-3',
      role: 'REPORTER',
      nickname: 'DemoErrorWithId',
      avatarUrl: null,
      playerUuid: reporterUuid3,
      siteAccountId: 'site-account-3001',
      team: 'Синие',
      screenshotUrl: null,
      check: fixtureCheck(
        'REPORTER',
        'ERROR',
        reporterUuid3,
        'check-error-3',
        'Демо-ошибка после выдачи идентификатора проверки.',
        { deliveryStatus: 'SEND_FAILED', materialsStatus: 'FAILED', littlemiceStatus: 'failed_client_error' },
      ),
    },
    reported: {
      participantId: 'participant-reported-3',
      role: 'REPORTED',
      nickname: 'DemoNotRequested',
      avatarUrl: null,
      playerUuid: reportedUuid3,
      siteAccountId: 'site-account-3002',
      team: 'Красные',
      screenshotUrl: null,
      check: fixtureCheck('REPORTED', 'NOT_REQUESTED', reportedUuid3, null),
    },
    flashback: { status: 'WAITING_FOR_MATCH_END', message: null, fileName: null },
  },
  {
    id: 'report-archive-error',
    createdAt: '2027-01-01T13:30:00.000Z',
    reason: 'Проверка может быть пройдена, но её материалы и профиль сайта доступны независимо.',
    matchId: 'match-demo-004',
    recordTick: null,
    map: 'Деревня',
    mode: 'CTF',
    reporter: {
      participantId: 'participant-reporter-4',
      role: 'REPORTER',
      nickname: 'DemoNoAccount',
      avatarUrl: null,
      playerUuid: reporterUuid4,
      siteAccountId: null,
      team: 'Зелёные',
      screenshotUrl: null,
      check: fixtureCheck(
        'REPORTER',
        'FAILED',
        reporterUuid4,
        'check-failed-4',
        'Проверка завершилась с ошибкой; профиль сайта не сопоставлен.',
      ),
    },
    reported: {
      participantId: 'participant-reported-4',
      role: 'REPORTED',
      nickname: 'DemoMaterialsMissing',
      avatarUrl: null,
      playerUuid: reportedUuid4,
      siteAccountId: 'site-account-4002',
      team: 'Жёлтые',
      screenshotUrl: null,
      check: fixtureCheck(
        'REPORTED',
        'PASSED',
        reportedUuid4,
        'check-materials-missing-4',
        'Проверка пройдена, но скриншот утрачен.',
        { deliveryStatus: 'ACCEPTED', materialsStatus: 'UNAVAILABLE', littlemiceStatus: 'passed' },
      ),
    },
    flashback: { status: 'ERROR', message: 'Демо-ошибка обработки архива.', fileName: null },
  },
  ...createAdditionalFixtureReports(26),
]

const fixtureHistories: Record<string, ReportParticipantHistoryView> = {
  'participant-reporter-1': {
    ...emptyHistory('REPORTER', reporterUuid1),
    reports: historySection(demoHistoryReports('REPORTER', 3)),
    siteRestrictions: historySection([
      {
        id: 'site-restriction-demo-1',
        title: 'Ограничение чата',
        reason: 'Демо-ограничение сайта',
        createdAt: '2026-12-30T09:00:00.000Z',
        expiresAt: null,
        isActive: true,
        state: 'active',
      },
    ]),
  },
  'participant-reported-1': {
    ...emptyHistory('REPORTED', reportedUuid1),
    reports: historySection([
      {
        id: 'history-entry-demo-1',
        reportId: 'report-check-unavailable',
        createdAt: '2027-01-01T11:20:00.000Z',
        role: 'REPORTER',
        reason: 'Предыдущая демо-жалоба с ролью игрока.',
      },
    ]),
    libertyBans: historySection([], 'unavailable', 'Демо-сбой LibertyBans; остальные разделы остаются видимыми.'),
  },
  'participant-reporter-2': {
    ...emptyHistory('REPORTER', reporterUuid2),
    libertyBans: historySection([
      {
        id: 'libertybans-demo-1',
        title: 'Mute',
        reason: 'Демо-наказание LibertyBans',
        createdAt: '2026-12-31T09:00:00.000Z',
        expiresAt: '2027-01-02T09:00:00.000Z',
        isActive: true,
        state: 'active',
      },
    ]),
  },
  'participant-reported-2': {
    player: { role: 'REPORTED', playerUuid: reportedUuid2 },
    reports: historySection([], 'error', 'Демо-ошибка истории репортов только для этого участника.'),
    siteRestrictions: historySection([], 'unavailable', 'Демо: история сайта временно недоступна.'),
    libertyBans: historySection([], 'unconfigured', 'Демо: LibertyBans не настроен.'),
  },
}

function copyParticipant(participant: ReportParticipantView): ReportParticipantView {
  return { ...participant, check: { ...participant.check } }
}

export function mapFixtureReportToDetail(report: FixtureReport): ReportDetailView {
  return {
    id: report.id,
    createdAt: report.createdAt,
    reason: report.reason,
    matchId: report.matchId,
    recordTick: report.recordTick,
    map: report.map,
    mode: report.mode,
    flashback: { ...report.flashback },
    participants: [copyParticipant(report.reporter), copyParticipant(report.reported)],
  }
}

export function mapFixtureReportToList(report: FixtureReport): ReportListItemView {
  return {
    id: report.id,
    createdAt: report.createdAt,
    updatedAt: report.updatedAt,
    reason: report.reason,
    map: report.map,
    mode: report.mode,
    flashback: {
      ...report.flashback,
      ready: report.flashback.ready ?? report.flashback.status === 'READY',
    },
    author: {
      nickname: report.reporter.nickname,
      avatarUrl: report.reporter.avatarUrl,
      playerUuid: report.reporter.playerUuid,
      siteAccountId: report.reporter.siteAccountId,
    },
    target: {
      nickname: report.reported.nickname,
      avatarUrl: report.reported.avatarUrl,
      playerUuid: report.reported.playerUuid,
      siteAccountId: report.reported.siteAccountId,
    },
    reporterCheck: { ...report.reporter.check },
    reportedCheck: { ...report.reported.check },
  }
}

function fixtureMaterialsReady(participant: ReportParticipantView) {
  if (participant.materialsHidden) return false
  const hasImage = Boolean(participant.screenshotUrl || participant.screenshot2Url)
  if (!hasImage || !participant.check.littlemiceUrl) return false
  const passed = participant.check.littlemiceStatus
    ? participant.check.littlemiceStatus === 'passed'
    : participant.check.status === 'PASSED'
  if (!passed) return false
  return participant.check.materialsStatus
    ? participant.check.materialsStatus === 'READY'
    : true
}

function fixtureArchiveStatus(report: FixtureReport) {
  switch (report.flashback.status) {
    case 'WAITING_FOR_MATCH_END':
      return 'PENDING'
    case 'PROCESSING':
      return 'PROCESSING'
    case 'READY':
      return 'READY'
    case 'ERROR':
      return 'FAILED'
    case 'UNAVAILABLE':
      return 'UNAVAILABLE'
  }
}

export function queryFixtureReports(
  reports: readonly FixtureReport[],
  query: ReportListFilters,
) {
  const q = query.q?.trim().toLowerCase()
  const from = query.from ? Date.parse(query.from) : null
  const to = query.to ? Date.parse(query.to) : null
  if (from != null && !Number.isFinite(from) || to != null && !Number.isFinite(to)) {
    throw new Error('Некорректная граница периода.')
  }
  if (from != null && to != null && from >= to) {
    throw new Error('Начало периода должно быть раньше конца.')
  }

  const direction = query.sort === 'asc' ? 1 : -1
  return reports.filter((report) => {
    if (q && !report.id.toLowerCase().includes(q)
      && !report.reporter.nickname.toLowerCase().includes(q)
      && !report.reported.nickname.toLowerCase().includes(q)) return false

    const submittedAt = Date.parse(report.createdAt)
    if (from != null && submittedAt < from) return false
    if (to != null && submittedAt >= to) return false

    if (query.materials && query.materials !== 'all') {
      const readyCount = [report.reporter, report.reported].filter(fixtureMaterialsReady).length
      if (query.materials === 'ready' && readyCount !== 2) return false
      if (query.materials === 'partial' && readyCount !== 1) return false
      if (query.materials === 'unavailable' && readyCount !== 0) return false
    }

    if (query.archiveStatus && query.archiveStatus !== 'all') {
      if (query.archiveStatus === 'READY'
        && (report.flashback.status !== 'READY' || report.flashback.ready === false)) return false
      if (query.archiveStatus !== 'READY' && fixtureArchiveStatus(report) !== query.archiveStatus) return false
    }
    return true
  }).sort((left, right) => {
    const timeDifference = Date.parse(left.createdAt) - Date.parse(right.createdAt)
    if (timeDifference) return timeDifference * direction
    const idDifference = left.id < right.id ? -1 : left.id > right.id ? 1 : 0
    return idDifference * direction
  })
}

export function createFixtureReportsDataSource(
  reports: readonly FixtureReport[] = fixtureReports,
): AdminReportsDataSource {
  const findReport = (reportId: string) => {
    const report = reports.find((item) => item.id === reportId)
    if (!report) throw new Error('Демо-репорт не найден.')
    return report
  }

  return {
    kind: 'fixtures',
    supportsListFilters: true,
    supportsNavigation: true,
    async listReports(_token, query, signal) {
      if (signal?.aborted) throw new DOMException('Aborted', 'AbortError')
      const filtered = queryFixtureReports(reports, query)
      const page = Math.max(1, query.page)
      const perPage = Math.max(1, query.perPage)
      const totalPages = Math.max(1, Math.ceil(filtered.length / perPage))
      const start = (page - 1) * perPage
      return {
        items: filtered.slice(start, start + perPage).map(mapFixtureReportToList),
        total: filtered.length,
        page,
        perPage,
        totalPages,
      }
    },
    async getReport(_token, reportId, signal) {
      if (signal?.aborted) throw new DOMException('Aborted', 'AbortError')
      return mapFixtureReportToDetail(findReport(reportId))
    },
    async getHistory(_token, reportId, signal) {
      if (signal?.aborted) throw new DOMException('Aborted', 'AbortError')
      const report = findReport(reportId)
      if (reportId === 'report-archive-error') {
        throw new Error('Демо-сбой общего запроса истории; карточка остаётся доступной.')
      }
      const seed = fixtureReports.findIndex((item) => item.id === reportId) + 1
      const historyFor = (participant: ReportParticipantView, role: ReportParticipantRole) => {
        const existing = fixtureHistories[participant.participantId]
        if (existing) return structuredClone(existing)
        return seed <= 4
          ? emptyHistory(role, participant.playerUuid)
          : longHistory(role, participant.playerUuid, seed)
      }
      return {
        reportId,
        reporter: historyFor(report.reporter, 'REPORTER'),
        reported: historyFor(report.reported, 'REPORTED'),
      }
    },
    async getReportNavigation(_token, reportId, query, signal) {
      if (signal?.aborted) throw new DOMException('Aborted', 'AbortError')
      const filtered = queryFixtureReports(reports, query)
      const index = filtered.findIndex((report) => report.id === reportId)
      if (index < 0) throw new Error('Демо-репорт не найден в текущей выборке.')
      return {
        previousId: filtered[index - 1]?.id ?? null,
        nextId: filtered[index + 1]?.id ?? null,
      }
    },
    async downloadFlashback(_token, reportId, signal, onProgress) {
      if (signal?.aborted) throw new DOMException('Aborted', 'AbortError')
      const report = findReport(reportId)
      if (report.flashback.status !== 'READY') {
        throw new Error('Демо-архив ещё не готов.')
      }
      // Валидный пустой ZIP только для явно включённого демонстрационного режима.
      const blob = new Blob(
        [new Uint8Array([0x50, 0x4b, 0x05, 0x06, ...Array<number>(18).fill(0)])],
        { type: 'application/zip' },
      )
      onProgress?.({ loaded: blob.size, total: blob.size })
      return blob
    },
  }
}
