import assert from 'node:assert/strict'
import test from 'node:test'
import {
  createFixtureReportsDataSource,
  fixtureReports,
  queryFixtureReports,
  type FixtureReport,
} from '../src/api/reportsFixtures.js'

const token = 'isolated-test-token'

function archiveStatus(report: FixtureReport) {
  switch (report.flashback.status) {
    case 'WAITING_FOR_MATCH_END': return 'PENDING'
    case 'PROCESSING': return 'PROCESSING'
    case 'READY': return 'READY'
    case 'ERROR': return 'FAILED'
    case 'UNAVAILABLE': return 'UNAVAILABLE'
  }
}

function materialsReady(report: FixtureReport) {
  return [report.reporter, report.reported].filter((participant) => {
    if (participant.materialsHidden || !participant.check.littlemiceUrl) return false
    if (!participant.screenshotUrl && !participant.screenshot2Url) return false
    const passed = participant.check.littlemiceStatus
      ? participant.check.littlemiceStatus === 'passed'
      : participant.check.status === 'PASSED'
    if (!passed) return false
    return participant.check.materialsStatus
      ? participant.check.materialsStatus === 'READY'
      : true
  }).length
}

test('demo сортирует все 30 записей до пагинации в обоих направлениях', async () => {
  const source = createFixtureReportsDataSource()
  const desc = await source.listReports(token, { page: 1, perPage: 100, sort: 'desc' })
  const asc = await source.listReports(token, { page: 1, perPage: 100, sort: 'asc' })

  assert.equal(desc.total, 30)
  assert.equal(desc.items.length, 30)
  assert.equal(desc.items[0]?.id, 'report-archive-error')
  assert.deepEqual(asc.items.map((item) => item.id), desc.items.map((item) => item.id).reverse())
  for (let index = 1; index < desc.items.length; index += 1) {
    assert.ok(Date.parse(desc.items[index - 1]!.createdAt) >= Date.parse(desc.items[index]!.createdAt))
  }
})

test('demo поиск работает по никам без учёта регистра и по префиксу ID', async () => {
  const source = createFixtureReportsDataSource()
  const byName = await source.listReports(token, { page: 1, perPage: 100, q: 'lexmorning' })
  assert.ok(byName.total > 0)
  assert.ok(byName.items.every((item) => (
    item.author.nickname.toLowerCase().includes('lexmorning')
    || item.target.nickname.toLowerCase().includes('lexmorning')
  )))

  const prefix = fixtureReports[10]!.id.slice(0, 8)
  const byId = await source.listReports(token, { page: 1, perPage: 100, q: prefix })
  assert.ok(byId.items.some((item) => item.id === fixtureReports[10]!.id))
  assert.ok(byId.items.every((item) => item.id.startsWith(prefix)))
})

test('from включительно, to исключительно', () => {
  const base = fixtureReports[0]!
  const first = { ...base, id: 'period-first', createdAt: '2027-01-01T00:00:00.000Z' }
  const second = { ...base, id: 'period-second', createdAt: '2027-01-02T00:00:00.000Z' }
  const result = queryFixtureReports([first, second], {
    from: first.createdAt,
    to: second.createdAt,
  })
  assert.deepEqual(result.map((report) => report.id), ['period-first'])
  assert.throws(() => queryFixtureReports([first, second], {
    from: second.createdAt,
    to: first.createdAt,
  }), /раньше конца/)
})

test('materials фильтрует обе роли, а не текущую страницу', async () => {
  const source = createFixtureReportsDataSource()
  const ready = await source.listReports(token, { page: 1, perPage: 100, materials: 'ready' })
  const partial = await source.listReports(token, { page: 1, perPage: 100, materials: 'partial' })
  const unavailable = await source.listReports(token, { page: 1, perPage: 100, materials: 'unavailable' })

  assert.ok(ready.total > 0)
  assert.ok(partial.total > 0)
  assert.ok(unavailable.total > 0)
  assert.equal(ready.total + partial.total + unavailable.total, 30)
  assert.ok(ready.items.every((item) => {
    const report = fixtureReports.find((candidate) => candidate.id === item.id)!
    return materialsReady(report) === 2
  }))
  assert.ok(partial.items.every((item) => {
    const report = fixtureReports.find((candidate) => candidate.id === item.id)!
    return materialsReady(report) === 1
  }))
  assert.ok(unavailable.items.every((item) => {
    const report = fixtureReports.find((candidate) => candidate.id === item.id)!
    return materialsReady(report) === 0
  }))
})

test('реплей фильтруется по всем пяти состояниям и legacy READY исключён', async () => {
  const source = createFixtureReportsDataSource()
  for (const status of ['PENDING', 'PROCESSING', 'READY', 'FAILED', 'UNAVAILABLE'] as const) {
    const response = await source.listReports(token, { page: 1, perPage: 100, archiveStatus: status })
    assert.ok(response.total > 0, status)
    assert.ok(response.items.every((item) => {
      const report = fixtureReports.find((candidate) => candidate.id === item.id)!
      return archiveStatus(report) === status
    }))
  }

  const legacy = {
    ...fixtureReports[0]!,
    flashback: { ...fixtureReports[0]!.flashback, ready: false },
  }
  assert.deepEqual(queryFixtureReports([legacy], { archiveStatus: 'READY' }), [])
})

test('при равном submittedAt вторичный ID сортируется в том же направлении', () => {
  const base = fixtureReports[0]!
  const first = { ...base, id: 'a', createdAt: '2027-01-01T00:00:00.000Z' }
  const second = { ...base, id: 'b', createdAt: first.createdAt }
  assert.deepEqual(queryFixtureReports([first, second], { sort: 'desc' }).map((report) => report.id), ['b', 'a'])
  assert.deepEqual(queryFixtureReports([first, second], { sort: 'asc' }).map((report) => report.id), ['a', 'b'])
})

test('direct navigation возвращает соседей текущей выборки и null на границах', async () => {
  const source = createFixtureReportsDataSource()
  const list = await source.listReports(token, { page: 1, perPage: 100, sort: 'desc' })
  const middle = list.items[1]!
  const navigation = await source.getReportNavigation!(token, middle.id, { sort: 'desc' })
  assert.deepEqual(navigation, {
    previousId: list.items[0]!.id,
    nextId: list.items[2]!.id,
  })

  const first = await source.getReportNavigation!(token, list.items[0]!.id, { sort: 'desc' })
  assert.equal(first.previousId, null)
  const last = await source.getReportNavigation!(token, list.items.at(-1)!.id, { sort: 'desc' })
  assert.equal(last.nextId, null)
})

test('demo UUID и истории получают различающиеся префиксы', async () => {
  const additional = fixtureReports.slice(4)
  assert.equal(new Set(additional.map((report) => report.id.slice(0, 8))).size, additional.length)

  const source = createFixtureReportsDataSource()
  const history = await source.getHistory(token, fixtureReports[10]!.id)
  const prefixes = history.reporter.reports.items.map((item) => item.reportId.slice(0, 8))
  assert.equal(new Set(prefixes).size, prefixes.length)
})
