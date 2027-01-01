const UUID = '[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}'

const REPORT_PATH = new RegExp(`^/api/admin/reports(?:/${UUID}(?:/(?:history|archive|navigation))?)?$`)
const LITTMICE_CHECK_PATH = new RegExp(`^/api/admin/littlemice/checks(?:/${UUID}(?:/(?:screenshot|screenshot2|log))?)?$`)
const ADMIN_USER_PATH = new RegExp(`^/api/admin/users/${UUID}$`)
const AUTH_WRITE_PATHS = new Set(['/api/auth/prepare', '/api/auth/authorize'])

export function isReadOnlyApiRequestAllowed(method: string | undefined, url: string | undefined) {
  const normalizedMethod = method?.toUpperCase()
  const pathname = (url ?? '').split('?', 1)[0] ?? ''

  // Только вход существующего пользователя через Discord. Регистрация и остальные записи запрещены.
  if (normalizedMethod === 'POST') return AUTH_WRITE_PATHS.has(pathname)
  if (normalizedMethod !== 'GET' && normalizedMethod !== 'HEAD') return false

  if (!pathname.startsWith('/api/admin/')) return true
  if (pathname === '/api/admin/me') return true

  return REPORT_PATH.test(pathname)
    || LITTMICE_CHECK_PATH.test(pathname)
    || ADMIN_USER_PATH.test(pathname)
}
