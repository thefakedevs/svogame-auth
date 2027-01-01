import assert from 'node:assert/strict'
import test from 'node:test'
import { fixtureReports } from '../src/api/reportsFixtures.js'
import type { ReportParticipantView } from '../src/api/reports.js'
import { canCompareReportGalleries } from '../src/components/admin/reports/reportImageUtils.js'
function gallery(participant: ReportParticipantView, src: string | null) {
  return {
    participant,
    images: [{
      id: `${participant.participantId}:0`,
      role: participant.role,
      nickname: participant.nickname,
      index: 0,
      sourceUrl: '/demo-image',
      src,
      loading: src == null,
      error: '',
      retry: () => {},
    }],
  }
}

test('сравнение доступно только когда оба изображения загружены', () => {
  const reporter = fixtureReports[0]!.reporter
  const reported = fixtureReports[0]!.reported
  const readyReporter = gallery(reporter, 'blob:reporter')
  const readyReported = gallery(reported, 'blob:reported')
  const loadingReported = gallery(reported, null)

  assert.equal(canCompareReportGalleries([readyReporter, readyReported]), true)
  assert.equal(canCompareReportGalleries([readyReporter, loadingReported]), false)
  assert.equal(canCompareReportGalleries([loadingReported, readyReporter]), false)
  assert.equal(canCompareReportGalleries([readyReporter]), false)
})
