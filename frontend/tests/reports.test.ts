import assert from 'node:assert/strict'
import test from 'node:test'
import { isAbortError } from '../src/api/http.js'
import {
  ReportsSourceUnavailableError,
  unavailableReportsDataSource,
  type ReportCheckView,
} from '../src/api/reports.js'
import {
  createFixtureReportsDataSource,
  fixtureReports,
  mapFixtureReportToDetail,
  mapFixtureReportToList,
} from '../src/api/reportsFixtures.js'
import {
  canDownloadFlashback,
  expectedLittlemiceUrl,
  flashbackDownloadName,
  flashbackStatusLabel,
  formatFileSize,
  formatReportListDate,
  formatShortReportId,
  getPaginationPages,
  getReportStatusPresentation,
  getReportCheckLink,
  getReportCheckResult,
  getReportMaterialsStatus,
  guardSiteHistorySection,
  hasPassedWithUnavailableMaterials,
  reportCheckStatusLabel,
  reportMaterialsStatusLabel,
  shouldPollFlashback,
  shouldShowReportCheckPendingNote,
} from '../src/components/admin/reports/reportPresentation.js'
import {
  adminReportPath,
  adminReportsPath,
  adminUserLittlemiceCheckPath,
} from '../src/routes/paths.js'

const token = 'isolated-test-token'

test('преобразование fixture сохраняет участников, длинную причину и разные ID', () => {
  const fixture = fixtureReports[0]!
  const listItem = mapFixtureReportToList(fixture)
  const detail = mapFixtureReportToDetail(fixture)

  assert.equal(listItem.author.nickname, fixture.reporter.nickname)
  assert.equal(listItem.target.nickname, fixture.reported.nickname)
  assert.equal(listItem.reason, fixture.reason)
  assert.ok(listItem.reason.length > 200)
  assert.equal(listItem.reason.includes('\n'), true)
  assert.equal(detail.participants[0].role, 'REPORTER')
  assert.equal(detail.participants[1].role, 'REPORTED')
  assert.notEqual(detail.participants[0].siteAccountId, detail.participants[0].playerUuid)
  assert.notEqual(detail.participants[0], fixture.reporter)
  assert.equal(fixture.reporter.avatarUrl, null)
})

test('ссылка LittleMice использует подтверждённые playerUuid и checkId, а не профиль', () => {
  const successful = fixtureReports[0]!
  const accepted = fixtureReports[1]!
  const errorWithId = fixtureReports[2]!
  const noAccount = fixtureReports[3]!

  assert.deepEqual(getReportCheckLink(successful.reporter.check, successful.reporter), {
    userId: successful.reporter.playerUuid,
    checkId: 'check-reporter-1',
  })
  assert.deepEqual(getReportCheckLink(accepted.reporter.check, accepted.reporter), {
    userId: accepted.reporter.playerUuid,
    checkId: 'check-accepted-2',
  })
  assert.equal(reportCheckStatusLabel(accepted.reporter.check.status), 'Запрос отправлен')
  assert.equal(getReportCheckLink(accepted.reported.check, accepted.reported), null)
  assert.deepEqual(getReportCheckLink(errorWithId.reporter.check, errorWithId.reporter), {
    userId: errorWithId.reporter.playerUuid,
    checkId: 'check-error-3',
  })
  assert.deepEqual(getReportCheckLink(noAccount.reporter.check, noAccount.reporter), {
    userId: noAccount.reporter.playerUuid,
    checkId: 'check-failed-4',
  })
  assert.equal(noAccount.reporter.siteAccountId, null, 'profile remains unavailable independently')
})

test('ссылка исключает чужую роль, UUID, URL и статусы без конкретной проверки', () => {
  const fixture = fixtureReports[0]!
  const participant = fixture.reporter
  const check = participant.check

  assert.equal(getReportCheckLink(check, { ...participant, role: 'REPORTED' }), null)
  assert.equal(getReportCheckLink(check, { ...participant, playerUuid: 'another-player' }), null)
  assert.equal(getReportCheckLink({ ...check, littlemiceUrl: '/api/admin/littlemice/checks/another' }, participant), null)
  assert.equal(getReportCheckLink({ ...check, littlemiceUrl: null }, participant), null)
  assert.equal(expectedLittlemiceUrl('check-reporter-1'), '/api/admin/littlemice/checks/check-reporter-1')

  const busy = fixtureReports[1]!.reported
  const malformedBusy = { ...busy.check, checkId: 'unexpected' } as unknown as ReportCheckView
  assert.equal(getReportCheckLink(malformedBusy, busy), null)
  assert.equal(getReportCheckLink({ ...check, deliveryStatus: 'BUSY' }, participant), null)
  assert.equal(getReportCheckLink(fixtureReports[2]!.reported.check, fixtureReports[2]!.reported), null)
})

test('ожидание не показывается для финального PASSED при deliveryStatus=ACCEPTED', () => {
  const finalPassed = {
    ...fixtureReports[0]!.reporter.check,
    deliveryStatus: 'ACCEPTED',
    littlemiceStatus: 'passed',
  }
  assert.equal(getReportCheckResult(finalPassed), 'PASSED')
  assert.equal(shouldShowReportCheckPendingNote(finalPassed), false)

  const pending = {
    ...fixtureReports[1]!.reporter.check,
    status: 'PENDING' as const,
    littlemiceStatus: 'pending',
  }
  assert.equal(shouldShowReportCheckPendingNote(pending), true)
  assert.equal(shouldShowReportCheckPendingNote(fixtureReports[1]!.reporter.check), true)

  const failed = {
    ...fixtureReports[0]!.reporter.check,
    status: 'FAILED' as const,
    littlemiceStatus: 'failed_timeout',
  }
  assert.equal(shouldShowReportCheckPendingNote(failed), false)
})

test('успешная проверка и недоступные материалы показываются независимо', () => {
  const check = fixtureReports[3]!.reported.check
  assert.equal(getReportCheckResult(check), 'PASSED')
  assert.equal(getReportMaterialsStatus(check), 'UNAVAILABLE')
  assert.equal(hasPassedWithUnavailableMaterials(check), true)
  assert.equal(reportMaterialsStatusLabel(getReportMaterialsStatus(check)), 'Материалы недоступны')

  const ready = fixtureReports[0]!.reporter.check
  assert.equal(getReportCheckResult(ready), 'PASSED')
  assert.equal(getReportMaterialsStatus(ready), 'READY')
  assert.equal(hasPassedWithUnavailableMaterials(ready), false)
})

test('все состояния Flashback имеют подписи, а скачивание доступно только в READY с методом', () => {
  const states = fixtureReports.map((report) => report.flashback.status)
  assert.deepEqual(new Set(states), new Set(['READY', 'PROCESSING', 'WAITING_FOR_MATCH_END', 'ERROR', 'UNAVAILABLE']))
  assert.equal(flashbackStatusLabel('WAITING_FOR_MATCH_END'), 'Ожидает конца матча')
  assert.equal(flashbackStatusLabel('PROCESSING'), 'Обработка')
  assert.equal(flashbackStatusLabel('READY'), 'Готов')
  assert.equal(flashbackStatusLabel('ERROR'), 'Ошибка архива')
  assert.equal(flashbackStatusLabel('UNAVAILABLE'), 'Запись недоступна')
  assert.equal(canDownloadFlashback(fixtureReports[0]!.flashback, true), true)
  assert.equal(canDownloadFlashback(fixtureReports[0]!.flashback, false), false)
  assert.equal(canDownloadFlashback(fixtureReports[1]!.flashback, true), false)
  assert.equal(canDownloadFlashback({ ...fixtureReports[0]!.flashback, ready: false }, true), false)
  assert.equal(flashbackDownloadName('bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb'), 'report-bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb.zip')
  assert.equal(flashbackDownloadName('../bad'), 'report-___bad.zip')
})

test('demo содержит 30 жалоб и длинные независимые истории', async () => {
  assert.ok(fixtureReports.length >= 30)
  const source = createFixtureReportsDataSource()
  const report = fixtureReports[10]!
  const history = await source.getHistory(token, report.id)
  assert.equal(history.reporter.reports.items.length, 12)
  assert.equal(history.reporter.libertyBans.items.length, 8)
  assert.equal(history.reporter.siteRestrictions.items.length, 5)
})

test('дата, размер файла, polling и тоны статусов соответствуют интерфейсу', () => {
  const now = new Date(2027, 0, 2, 12, 0)
  assert.equal(formatReportListDate(new Date(2027, 0, 2, 9, 0).toISOString(), now).day, 'Сегодня')
  assert.equal(formatReportListDate(new Date(2027, 0, 1, 9, 0).toISOString(), now).day, 'Вчера')
  assert.equal(formatShortReportId('abcdefgh123'), 'abcdefgh')
  assert.equal(formatShortReportId('abcdefgh1234', ['abcdefgh9876']), 'abcdefgh…1234')
  const compactDate = formatReportListDate(new Date(2026, 11, 30, 19, 15).toISOString(), now)
  assert.equal(compactDate.day, '30 дек. 2026')
  assert.equal(compactDate.day.includes('г.'), false)
  assert.match(compactDate.time, /^\d{2}:\d{2}$/)
  assert.equal(formatFileSize(1024), '1.0 КБ')
  assert.equal(formatFileSize(1024 * 1024), '1.0 МБ')
  assert.equal(shouldPollFlashback('PROCESSING', true), true)
  assert.equal(shouldPollFlashback('WAITING_FOR_MATCH_END', true), true)
  assert.equal(shouldPollFlashback('READY', true), false)
  assert.equal(shouldPollFlashback('PROCESSING', false), false)

  assert.deepEqual(getReportStatusPresentation(fixtureReports[0]!.reporter.check), { tone: 'success', icon: 'check' })
  assert.deepEqual(getReportStatusPresentation(fixtureReports[1]!.reporter.check), { tone: 'info', icon: 'clock' })
  assert.deepEqual(getReportStatusPresentation(fixtureReports[1]!.reported.check), { tone: 'warning', icon: 'clock' })
  assert.deepEqual(getReportStatusPresentation(fixtureReports[2]!.reporter.check), { tone: 'error', icon: 'alert' })
  assert.deepEqual(getReportStatusPresentation(fixtureReports[2]!.reported.check), { tone: 'muted', icon: 'minus' })
  assert.deepEqual(getReportStatusPresentation(fixtureReports[3]!.reported.check), { tone: 'error', icon: 'alert' })
  assert.deepEqual(getReportStatusPresentation(fixtureReports[4]!.reporter.check), { tone: 'warning', icon: 'alert' })
})

test('короткий UUID добавляет различающийся сегмент при совпадении префикса и суффикса', () => {
  const first = '00000017-6020-4000-8000-1a2b3c4d5e6f'
  const second = '00000017-6030-4000-8000-1a2b3c4d5e6f'
  const collisionIds = [first, second]

  assert.equal(formatShortReportId(first, collisionIds), '00000017…6020…5e6f')
  assert.equal(formatShortReportId(second, collisionIds), '00000017…6030…5e6f')
  assert.notEqual(formatShortReportId(first, collisionIds), formatShortReportId(second, collisionIds))
  assert.equal(formatShortReportId('abcdefgh1234', ['abcdefgh9876']), 'abcdefgh…1234')
  assert.equal(formatShortReportId('abcdefgh123'), 'abcdefgh')

  const lastPartA = '00000017-6020-4000-8000-aaaa11112222'
  const lastPartB = '00000017-6020-4000-8000-bbbb11112222'
  assert.equal(
    formatShortReportId(lastPartA, [lastPartA, lastPartB]),
    '00000017…6020-4000-8000-a…2222',
  )
  assert.equal(
    formatShortReportId(lastPartB, [lastPartA, lastPartB]),
    '00000017…6020-4000-8000-b…2222',
  )
})

test('пагинация сохраняет принятый на сайте набор страниц', () => {
  assert.deepEqual(getPaginationPages(5, 10), [1, 4, 5, 6, 10])
  assert.deepEqual(getPaginationPages(1, 1), [1])
  assert.deepEqual(getPaginationPages(10, 10), [1, 9, 10])
})

test('источник списка поддерживает страницы и честную пустую выдачу', async () => {
  const source = createFixtureReportsDataSource()
  const secondPage = await source.listReports(token, { page: 2, perPage: 2 })
  assert.equal(secondPage.total, 30)
  assert.equal(secondPage.totalPages, 15)
  assert.equal(secondPage.items.length, 2)
  assert.equal(secondPage.items[0]!.id, 'report-check-unavailable')

  const emptySource = createFixtureReportsDataSource([])
  const empty = await emptySource.listReports(token, { page: 1, perPage: 20 })
  assert.deepEqual(empty, { items: [], total: 0, page: 1, perPage: 20, totalPages: 1 })
})

test('карточка открывается по ID, а неизвестный ID остаётся ошибкой', async () => {
  const source = createFixtureReportsDataSource()
  const detail = await source.getReport(token, 'report-check-unavailable')
  assert.equal(detail.id, 'report-check-unavailable')
  assert.equal(detail.participants.length, 2)
  await assert.rejects(source.getReport(token, 'missing-report'), /Демо-репорт не найден/)
})

test('один запрос истории возвращает обе стороны с независимыми источниками', async () => {
  const source = createFixtureReportsDataSource()
  const original = source.getHistory.bind(source)
  let calls = 0
  source.getHistory = async (authToken, reportId) => {
    calls += 1
    return original(authToken, reportId)
  }

  const history = await source.getHistory(token, 'report-check-unavailable')
  assert.equal(calls, 1)
  assert.equal(history.reportId, 'report-check-unavailable')
  assert.equal(history.reporter.reports.status, 'ok')
  assert.equal(history.reported.reports.status, 'error')
  assert.equal(history.reported.siteRestrictions.status, 'unavailable')
  assert.equal(history.reported.libertyBans.status, 'unconfigured')
})

test('только ok с пустым items означает отсутствие записей', async () => {
  const source = createFixtureReportsDataSource()
  const history = await source.getHistory(token, 'report-long-reason')
  assert.equal(history.reported.reports.status, 'ok')
  assert.equal(history.reported.libertyBans.status, 'unavailable')
  assert.equal(history.reported.siteRestrictions.status, 'ok')
  assert.deepEqual(history.reported.siteRestrictions.items, [])

  const empty = await source.getHistory(token, 'report-waiting')
  assert.equal(empty.reporter.reports.status, 'ok')
  assert.deepEqual(empty.reporter.reports.items, [])
  assert.equal(empty.reporter.libertyBans.status, 'unconfigured')
})

test('site history скрыта без подтверждённого аккаунта даже при ok и пустом items', async () => {
  const source = createFixtureReportsDataSource()
  const history = await source.getHistory(token, 'report-waiting')
  const section = history.reporter.siteRestrictions
  assert.equal(section.status, 'ok')
  assert.deepEqual(section.items, [])

  const guarded = guardSiteHistorySection(section, false)
  assert.equal(guarded.status, 'unavailable')
  assert.deepEqual(guarded.items, [])
  assert.match(guarded.message ?? '', /отсутствие ограничений не подтверждено/)
  assert.equal(guardSiteHistorySection(section, true), section)
})

test('сбой общего запроса истории не удаляет сохранённую карточку', async () => {
  const source = createFixtureReportsDataSource()
  const report = await source.getReport(token, 'report-archive-error')
  assert.equal(report.id, 'report-archive-error')
  await assert.rejects(source.getHistory(token, report.id), /карточка остаётся доступной/)
})

test('демо-скачивание возвращает ZIP только для готового архива', async () => {
  const source = createFixtureReportsDataSource()
  const progress: Array<{ loaded: number; total: number | null }> = []
  const blob = await source.downloadFlashback!(token, 'report-long-reason', undefined, (next) => progress.push(next))
  const bytes = new Uint8Array(await blob.arrayBuffer())
  assert.deepEqual(progress.at(-1), { loaded: 22, total: 22 })
  assert.equal(blob.type, 'application/zip')
  assert.equal(bytes.length, 22)
  assert.deepEqual(Array.from(bytes.slice(0, 4)), [0x50, 0x4b, 0x05, 0x06])
  await assert.rejects(source.downloadFlashback!(token, 'report-check-unavailable'), /ещё не готов/)
})

test('demo-источник совместим с AbortSignal', async () => {
  const source = createFixtureReportsDataSource()
  const controller = new AbortController()
  await source.getHistory(token, 'report-long-reason', controller.signal)
  const blob = await source.downloadFlashback!(token, 'report-long-reason', controller.signal)
  assert.equal(blob.type, 'application/zip')

  controller.abort()
  await assert.rejects(
    source.getHistory(token, 'report-long-reason', controller.signal),
    (cause) => isAbortError(cause),
  )
  await assert.rejects(
    source.downloadFlashback!(token, 'report-long-reason', controller.signal),
    (cause) => isAbortError(cause),
  )
})

test('источник без интеграции честно недоступен и не предлагает скачивание', async () => {
  assert.equal(unavailableReportsDataSource.kind, 'unavailable')
  assert.equal(unavailableReportsDataSource.downloadFlashback, undefined)
  await assert.rejects(
    unavailableReportsDataSource.listReports(token, { page: 1, perPage: 20 }),
    ReportsSourceUnavailableError,
  )
  await assert.rejects(unavailableReportsDataSource.getHistory(token, 'any-report'), ReportsSourceUnavailableError)
})

test('маршруты репорта и проверки кодируют разные идентификаторы', () => {
  assert.equal(adminReportsPath(), '/admin/reports')
  assert.equal(adminReportPath('report/1'), '/admin/reports/report%2F1')
  assert.equal(
    adminUserLittlemiceCheckPath('player-uuid-1', 'check-1'),
    '/admin/users/player-uuid-1/littlemice/check-1',
  )
})
