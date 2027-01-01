import assert from 'node:assert/strict'
import test from 'node:test'
import { isReadOnlyApiRequestAllowed } from '../vite.read-only.js'

const reportId = 'bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb'
const checkId = 'dddddddd-dddd-4ddd-8ddd-dddddddddddd'
const userId = '11111111-1111-4111-8111-111111111111'

test('read-only guard разрешает просмотр репортов, истории, ZIP и материалов', () => {
  const allowed = [
    '/api/admin/me',
    '/api/admin/reports?page=1&perPage=20',
    `/api/admin/reports/${reportId}`,
    `/api/admin/reports/${reportId}/history`,
    `/api/admin/reports/${reportId}/archive`,
    `/api/admin/reports/${reportId}/navigation?q=Lex&sort=asc`,
    '/api/admin/littlemice/checks',
    `/api/admin/littlemice/checks/${checkId}`,
    `/api/admin/littlemice/checks/${checkId}/screenshot`,
    `/api/admin/littlemice/checks/${checkId}/screenshot2`,
    `/api/admin/littlemice/checks/${checkId}/log`,
    `/api/admin/users/${userId}`,
    '/api/auth/poll/test',
    `/api/skins/${userId}`,
  ]

  for (const url of allowed) {
    assert.equal(isReadOnlyApiRequestAllowed('GET', url), true, url)
  }
  assert.equal(isReadOnlyApiRequestAllowed('HEAD', `/api/admin/reports/${reportId}/archive`), true)
})

test('из записывающих запросов разрешён только Discord login handshake', () => {
  assert.equal(isReadOnlyApiRequestAllowed('POST', '/api/auth/prepare'), true)
  assert.equal(isReadOnlyApiRequestAllowed('POST', '/api/auth/authorize'), true)
  assert.equal(isReadOnlyApiRequestAllowed('POST', '/api/auth/register'), false)
  assert.equal(isReadOnlyApiRequestAllowed('POST', '/api/auth/logout'), false)
})

test('guard блокирует изменения и чужие админ-разделы', () => {
  const blocked = [
    ['POST', `/api/admin/reports/${reportId}/archive`],
    ['DELETE', `/api/admin/users/${userId}/restrictions/chat`],
    ['PATCH', `/api/admin/users/${userId}`],
    ['POST', '/api/admin/service-tokens'],
    ['POST', '/api/user/me/shop/orders'],
    ['GET', '/api/admin/service-tokens'],
    ['GET', '/api/admin/users'],
    ['GET', `/api/admin/users/${userId}/restrictions`],
    ['GET', `/api/admin/users/${userId}/littlemice-checks`],
    ['GET', '/api/admin/reports/not-a-uuid'],
    ['GET', `/api/admin/reports/${reportId}/../service-tokens`],
    ['GET', `/api/admin/littlemice/checks/${checkId}/unknown`],
    ['CONNECT', '/api/admin/reports'],
  ] as const

  for (const [method, url] of blocked) {
    assert.equal(isReadOnlyApiRequestAllowed(method, url), false, `${method} ${url}`)
  }
})
