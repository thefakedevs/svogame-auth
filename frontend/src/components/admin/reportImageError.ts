import { ApiError, toDisplayError } from '../../api/http.js'

export function getReportImageErrorMessage(cause: unknown) {
  if (cause instanceof ApiError && cause.status === 404) return 'Снимок недоступен'
  return toDisplayError(cause, 'Не удалось загрузить изображение.')
}
