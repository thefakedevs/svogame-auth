import assert from 'node:assert/strict'
import test from 'node:test'
import { ApiError } from '../src/api/http.js'
import { getReportImageErrorMessage } from '../src/components/admin/reportImageError.js'
import { getReportStatusPresentation } from '../src/components/admin/reports/reportPresentation.js'
import { fixtureReports } from '../src/api/reportsFixtures.js'

test('HTTP 404 изображения локализуется, другие ошибки сохраняют текст', () => {
  assert.equal(getReportImageErrorMessage(new ApiError({
    kind: 'http',
    status: 404,
    message: 'Screenshot not found',
  })), 'Снимок недоступен')

  assert.equal(getReportImageErrorMessage(new ApiError({
    kind: 'http',
    status: 503,
    message: 'Storage unavailable',
  })), 'Storage unavailable')
})

test('ошибка файла меняет материалы, но не результат LM', () => {
  const check = fixtureReports[0]!.reporter.check
  const metadata = getReportStatusPresentation(check)
  const failedImage = getReportStatusPresentation(check, 'UNAVAILABLE')

  assert.equal(metadata.tone, 'success')
  assert.equal(failedImage.tone, 'error')
  assert.equal(failedImage.icon, 'alert')
})
