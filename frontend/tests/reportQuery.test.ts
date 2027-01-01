import assert from 'node:assert/strict'
import test from 'node:test'
import {
  getReportPeriodRange,
  normalizeReportArchiveFilter,
  normalizeReportMaterialFilter,
  reportFiltersToSearchParams,
  reportListStateToQuery,
} from '../src/api/reportQuery.js'

const state = {
  page: 2,
  perPage: 50,
  q: '  Demo  ',
  period: 'today',
  materials: 'partial',
  replay: 'processing',
  sort: 'asc' as const,
}

test('legacy и canonical значения фильтров нормализуются', () => {
  assert.equal(normalizeReportArchiveFilter('ready'), 'READY')
  assert.equal(normalizeReportArchiveFilter('PENDING'), 'PENDING')
  assert.equal(normalizeReportArchiveFilter('processing'), 'PROCESSING')
  assert.equal(normalizeReportArchiveFilter('failed'), 'FAILED')
  assert.equal(normalizeReportArchiveFilter('unavailable'), 'UNAVAILABLE')
  assert.equal(normalizeReportArchiveFilter('unknown'), 'all')
  assert.equal(normalizeReportMaterialFilter('partial'), 'partial')
  assert.equal(normalizeReportMaterialFilter('unknown'), 'all')
})

test('сегодня, вчера и 7 дней используют границы календаря отображения', () => {
  const now = new Date(2027, 0, 2, 0, 30)
  assert.deepEqual(getReportPeriodRange('today', now), {
    from: new Date(2027, 0, 2).toISOString(),
    to: new Date(2027, 0, 3).toISOString(),
  })
  assert.deepEqual(getReportPeriodRange('yesterday', now), {
    from: new Date(2027, 0, 1).toISOString(),
    to: new Date(2027, 0, 2).toISOString(),
  })
  assert.deepEqual(getReportPeriodRange('week', now), {
    from: new Date(2026, 11, 27).toISOString(),
    to: new Date(2027, 0, 3).toISOString(),
  })
  assert.deepEqual(getReportPeriodRange('all', now), {})
})

test('UI state преобразуется в canonical A0 query', () => {
  const query = reportListStateToQuery(state, new Date(2027, 0, 2, 0, 30))
  assert.equal(query.page, 2)
  assert.equal(query.perPage, 50)
  assert.equal(query.q, 'Demo')
  assert.equal(query.from, new Date(2027, 0, 2).toISOString())
  assert.equal(query.to, new Date(2027, 0, 3).toISOString())
  assert.equal(query.materials, 'partial')
  assert.equal(query.archiveStatus, 'PROCESSING')
  assert.equal(query.sort, 'asc')
})

test('list и navigation сериализуют одинаковые фильтры без потерь', () => {
  const query = reportListStateToQuery(state, new Date(2027, 0, 2, 0, 30))
  const list = reportFiltersToSearchParams(query, { page: query.page, perPage: query.perPage })
  const navigation = reportFiltersToSearchParams(query)

  assert.equal(list.get('page'), '2')
  assert.equal(list.get('perPage'), '50')
  assert.equal(navigation.get('page'), null)
  assert.equal(navigation.get('perPage'), null)
  for (const params of [list, navigation]) {
    assert.equal(params.get('q'), 'Demo')
    assert.equal(params.get('from'), query.from)
    assert.equal(params.get('to'), query.to)
    assert.equal(params.get('materials'), 'partial')
    assert.equal(params.get('archiveStatus'), 'PROCESSING')
    assert.equal(params.get('sort'), 'asc')
  }

  const defaults = reportFiltersToSearchParams({ materials: 'all', archiveStatus: 'all', sort: 'desc' })
  assert.equal(defaults.size, 0)
})
