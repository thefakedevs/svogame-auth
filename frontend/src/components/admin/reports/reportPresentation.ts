import type {
  ReportCheckView,
  ReportFlashbackView,
  ReportHistorySection,
  ReportParticipantRole,
  ReportPersonView,
  ReportPunishmentView,
} from '../../../api/reports.js'

const dateTimeFormatter = new Intl.DateTimeFormat('ru-RU', {
  day: '2-digit',
  month: 'short',
  year: 'numeric',
  hour: '2-digit',
  minute: '2-digit',
})

export type ReportMaterialsStatus = 'NOT_REQUESTED' | 'PENDING' | 'READY' | 'FAILED' | 'UNAVAILABLE' | 'UNKNOWN'

const DELIVERY_STATUSES_WITHOUT_CHECK_ID = new Set([
  'NOT_REQUESTED',
  'BUSY',
  'INVALID_PLAYER',
  'PLAYER_NOT_FOUND',
  'NOT_CONFIGURED',
  'CONTROLLER_ABSENT',
])

export function formatReportDateTime(value: string | null | undefined) {
  if (!value) return '—'
  const date = new Date(value)
  return Number.isNaN(date.getTime()) ? value : dateTimeFormatter.format(date).replace(', ', ' ')
}

export function reportRoleLabel(role: ReportParticipantRole) {
  return role === 'REPORTER' ? 'Автор жалобы' : 'Указанный игрок'
}

export function formatReportListDate(value: string, now = new Date()) {
  const date = new Date(value)
  if (Number.isNaN(date.getTime())) return { day: value, time: '', title: value }
  const calendarDay = (input: Date) => Math.floor(
    Date.UTC(input.getFullYear(), input.getMonth(), input.getDate()) / 86_400_000,
  )
  const dayDistance = calendarDay(now) - calendarDay(date)
  const time = new Intl.DateTimeFormat('ru-RU', { hour: '2-digit', minute: '2-digit' }).format(date)
  const day = dayDistance === 0
    ? 'Сегодня'
    : dayDistance === 1
      ? 'Вчера'
      : new Intl.DateTimeFormat('ru-RU', {
        day: 'numeric',
        month: 'short',
        year: date.getFullYear() === now.getFullYear() ? undefined : 'numeric',
      }).format(date).replace(/\s*г\.$/, '')
  return { day, time, title: formatReportDateTime(value) }
}

export function formatShortReportId(value: string, collisionValues: readonly string[] = []) {
  const prefix = value.slice(0, 8)
  const prefixCollisions = collisionValues.filter(
    (candidate) => candidate !== value && candidate.slice(0, 8) === prefix,
  )
  if (prefixCollisions.length === 0) return prefix

  const suffix = value.slice(-4)
  const suffixCollisions = prefixCollisions.filter((candidate) => candidate.slice(-4) === suffix)
  if (suffixCollisions.length === 0) return `${prefix}…${suffix}`

  const parts = value.split('-')
  if (parts.length === 5) {
    const otherParts = suffixCollisions.map((candidate) => candidate.split('-'))
    for (let index = 1; index <= 3; index += 1) {
      if (otherParts.some((other) => other[index] !== parts[index])) {
        return `${prefix}…${parts.slice(1, index + 1).join('-')}…${suffix}`
      }
    }

    const last = parts[4]
    let length = 1
    while (length < last.length - 3 && otherParts.every(
      (other) => other[4]?.slice(0, length) === last.slice(0, length),
    )) {
      length += 1
    }
    return `${prefix}…${parts.slice(1, 4).join('-')}-${last.slice(0, length)}…${suffix}`
  }

  return `${prefix}…${value.slice(8, -4)}…${suffix}`
}

export function formatFileSize(value: number | null | undefined) {
  if (value == null || value < 0) return ''
  if (value < 1024) return `${value} Б`
  if (value < 1024 * 1024) return `${(value / 1024).toFixed(1)} КБ`
  return `${(value / 1024 / 1024).toFixed(1)} МБ`
}

export function shouldPollFlashback(status: ReportFlashbackView['status'], pageVisible: boolean) {
  return pageVisible && (status === 'WAITING_FOR_MATCH_END' || status === 'PROCESSING')
}

export function reportCheckStatusLabel(status: ReportCheckView['status']) {
  switch (status) {
    case 'ACCEPTED':
      return 'Запрос отправлен'
    case 'BUSY':
      return 'Клиент занят'
    case 'PENDING':
      return 'Ожидает результата'
    case 'PASSED':
      return 'Пройдена'
    case 'FAILED':
      return 'Не пройдена'
    case 'ERROR':
      return 'Ошибка проверки'
    case 'NOT_REQUESTED':
      return 'Не запрошена'
    case 'UNAVAILABLE':
      return 'Состояние недоступно'
    case 'DETAIL_REQUIRED':
      return 'Статусы в карточке'
  }
}

export function reportCheckStatusClass(status: ReportCheckView['status']) {
  if (status === 'PASSED') return 'ui-badge ui-badge-success'
  if (status === 'ACCEPTED' || status === 'PENDING') return 'ui-badge ui-badge-secondary'
  if (status === 'FAILED' || status === 'ERROR' || status === 'UNAVAILABLE') return 'ui-badge ui-badge-warning'
  return 'ui-badge ui-badge-neutral'
}

export function getReportCheckResult(check: ReportCheckView): ReportCheckView['status'] {
  if (check.deliveryStatus === 'NOT_REQUESTED') return 'NOT_REQUESTED'
  if (check.deliveryStatus === 'BUSY') return 'BUSY'
  if (check.deliveryStatus && check.deliveryStatus !== 'ACCEPTED') return 'ERROR'
  if (check.littlemiceStatus === 'passed') return 'PASSED'
  if (check.littlemiceStatus?.startsWith('failed')) return 'FAILED'
  if (check.littlemiceStatus === 'pending') return 'PENDING'
  if (check.deliveryStatus === 'ACCEPTED') return 'ACCEPTED'
  return check.status
}

export function getReportMaterialsStatus(check: ReportCheckView): ReportMaterialsStatus {
  if (check.materialsStatus === 'NOT_REQUESTED'
    || check.materialsStatus === 'PENDING'
    || check.materialsStatus === 'READY'
    || check.materialsStatus === 'FAILED'
    || check.materialsStatus === 'UNAVAILABLE') {
    return check.materialsStatus
  }

  switch (check.status) {
    case 'PASSED':
      return 'READY'
    case 'ACCEPTED':
    case 'PENDING':
      return 'PENDING'
    case 'FAILED':
      return 'FAILED'
    case 'NOT_REQUESTED':
      return 'NOT_REQUESTED'
    case 'DETAIL_REQUIRED':
      return 'UNKNOWN'
    default:
      return 'UNAVAILABLE'
  }
}

export function shouldShowReportCheckPendingNote(check: ReportCheckView) {
  const result = getReportCheckResult(check)
  return result === 'ACCEPTED' || result === 'PENDING'
}

export function reportCheckResultLabel(check: ReportCheckView) {
  const status = getReportCheckResult(check)
  if (status === 'ERROR' && check.deliveryStatus && check.deliveryStatus !== 'ACCEPTED') {
    return 'Ошибка доставки'
  }
  return reportCheckStatusLabel(status)
}

export function reportMaterialsStatusLabel(status: ReportMaterialsStatus) {
  switch (status) {
    case 'NOT_REQUESTED':
      return 'Материалы не запрошены'
    case 'PENDING':
      return 'Материалы ожидаются'
    case 'READY':
      return 'Материалы готовы'
    case 'FAILED':
      return 'Материалы не получены'
    case 'UNAVAILABLE':
      return 'Материалы недоступны'
    case 'UNKNOWN':
      return 'Материалы в карточке'
  }
}

export function reportMaterialsStatusClass(status: ReportMaterialsStatus) {
  if (status === 'READY') return 'ui-badge ui-badge-success'
  if (status === 'PENDING') return 'ui-badge ui-badge-secondary'
  if (status === 'FAILED' || status === 'UNAVAILABLE') return 'ui-badge ui-badge-warning'
  return 'ui-badge ui-badge-neutral'
}

export function hasPassedWithUnavailableMaterials(check: ReportCheckView) {
  return getReportCheckResult(check) === 'PASSED'
    && getReportMaterialsStatus(check) === 'UNAVAILABLE'
}

export function guardSiteHistorySection(
  section: ReportHistorySection<ReportPunishmentView>,
  siteAccountConfirmed: boolean,
): ReportHistorySection<ReportPunishmentView> {
  if (siteAccountConfirmed || section.status !== 'ok') return section
  return {
    status: 'unavailable',
    items: [],
    message: 'Аккаунт сайта не сопоставлен; записи и пустой результат скрыты, отсутствие ограничений не подтверждено.',
  }
}

export function flashbackStatusLabel(status: ReportFlashbackView['status']) {
  switch (status) {
    case 'WAITING_FOR_MATCH_END':
      return 'Ожидает конца матча'
    case 'PROCESSING':
      return 'Обработка'
    case 'READY':
      return 'Готов'
    case 'ERROR':
      return 'Ошибка архива'
    case 'UNAVAILABLE':
      return 'Запись недоступна'
  }
}

export function flashbackStatusClass(status: ReportFlashbackView['status']) {
  if (status === 'READY') return 'ui-badge ui-badge-success'
  if (status === 'ERROR') return 'ui-badge ui-badge-warning'
  if (status === 'PROCESSING' || status === 'WAITING_FOR_MATCH_END') return 'ui-badge ui-badge-secondary'
  return 'ui-badge ui-badge-neutral'
}

export function expectedLittlemiceUrl(checkId: string) {
  return `/api/admin/littlemice/checks/${encodeURIComponent(checkId)}`
}

export function getReportCheckLink(
  check: ReportCheckView,
  participant: Pick<ReportPersonView, 'role' | 'playerUuid'>,
) {
  if (check.deliveryStatus && DELIVERY_STATUSES_WITHOUT_CHECK_ID.has(check.deliveryStatus)) return null
  if (check.status === 'BUSY'
    || check.status === 'NOT_REQUESTED'
    || check.status === 'UNAVAILABLE'
    || check.status === 'DETAIL_REQUIRED') return null
  if (!check.checkId || check.role !== participant.role) return null
  if (check.playerUuid !== participant.playerUuid) return null
  if (check.littlemiceUrl !== expectedLittlemiceUrl(check.checkId)) return null

  return {
    userId: participant.playerUuid,
    checkId: check.checkId,
  }
}

export function canDownloadFlashback(
  flashback: ReportFlashbackView,
  hasDownloadMethod: boolean,
) {
  return flashback.status === 'READY' && flashback.ready !== false && hasDownloadMethod
}

export function flashbackDownloadName(reportId: string) {
  const safeId = reportId.replace(/[^a-zA-Z0-9_-]/g, '_').slice(0, 128) || 'unknown'
  return `report-${safeId}.zip`
}

export type ReportStatusTone = 'success' | 'info' | 'warning' | 'error' | 'muted'
export type ReportStatusIcon = 'check' | 'clock' | 'alert' | 'close' | 'minus'

export function getReportStatusPresentation(
  check: ReportCheckView,
  materialsOverride?: ReportMaterialsStatus,
): {
  tone: ReportStatusTone
  icon: ReportStatusIcon
} {
  const result = getReportCheckResult(check)
  const materials = materialsOverride ?? getReportMaterialsStatus(check)

  if (result === 'NOT_REQUESTED' || result === 'DETAIL_REQUIRED' || result === 'UNAVAILABLE') {
    return { tone: 'muted', icon: 'minus' }
  }
  if (result === 'BUSY') return { tone: 'warning', icon: 'clock' }
  if (result === 'FAILED' || result === 'ERROR') return { tone: 'error', icon: 'alert' }
  if (materials === 'READY') return { tone: 'success', icon: 'check' }
  if (materials === 'UNAVAILABLE') return { tone: 'error', icon: 'alert' }
  if (materials === 'FAILED') {
    return result === 'PASSED'
      ? { tone: 'warning', icon: 'alert' }
      : { tone: 'error', icon: 'alert' }
  }
  if (result === 'ACCEPTED' || result === 'PENDING' || materials === 'PENDING') {
    return { tone: 'info', icon: 'clock' }
  }
  return { tone: 'muted', icon: 'minus' }
}

export function getPaginationPages(page: number, totalPages: number) {
  const normalizedTotal = Math.max(1, totalPages)
  const pages = new Set(
    [1, normalizedTotal, page - 1, page, page + 1]
      .filter((item) => item >= 1 && item <= normalizedTotal),
  )
  return Array.from(pages).sort((left, right) => left - right)
}
