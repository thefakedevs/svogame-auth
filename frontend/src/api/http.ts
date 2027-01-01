export type ApiErrorKind = 'http' | 'network' | 'parse'

export function isAbortError(error: unknown): boolean {
  if (error instanceof ApiError) return isAbortError(error.details)
  if (typeof error !== 'object' || error === null || !('name' in error)) return false
  return error.name === 'AbortError'
}

export class ApiError extends Error {
  public readonly kind: ApiErrorKind
  public readonly status: number
  public readonly statusText: string
  public readonly details?: unknown

  constructor(params: {
    kind: ApiErrorKind
    message: string
    status?: number
    statusText?: string
    details?: unknown
  }) {
    super(params.message)
    this.name = 'ApiError'
    this.kind = params.kind
    this.status = params.status ?? 0
    this.statusText = params.statusText ?? ''
    this.details = params.details
  }

  isAuthError(): boolean {
    return this.status === 401 || this.status === 403
  }

  isNetworkError(): boolean {
    return this.kind === 'network'
  }

  isServerError(): boolean {
    return this.status >= 500
  }
}

interface RequestOptions extends RequestInit {
  parseAs?: 'json' | 'text'
}

function buildFallbackMessage(status: number, statusText: string): string {
  if (status === 0) {
    return 'Не удалось связаться с сервером. Проверьте подключение и попробуйте еще раз.'
  }
  if (status === 401 || status === 403) {
    return 'Сессия больше недействительна. Войдите снова.'
  }
  if (status === 404) {
    return 'Запрошенные данные не найдены.'
  }
  if (status >= 500) {
    return 'Сервис временно недоступен. Попробуйте позже.'
  }
  return statusText || 'Не удалось выполнить запрос.'
}

async function readResponseBody(response: Response): Promise<unknown> {
  if (response.status === 204) {
    return null
  }

  const contentType = response.headers.get('content-type') ?? ''

  if (contentType.includes('application/json')) {
    try {
      return await response.json()
    } catch (error) {
      if (isAbortError(error)) throw error
      return null
    }
  }

  try {
    return await response.text()
  } catch (error) {
    if (isAbortError(error)) throw error
    return null
  }
}

function extractErrorMessage(body: unknown): string | null {
  if (!body) return null
  if (typeof body === 'string') {
    const trimmed = body.trim()
    return trimmed || null
  }
  if (typeof body === 'object') {
    const record = body as Record<string, unknown>
    for (const key of ['error', 'message', 'detail']) {
      const value = record[key]
      if (typeof value === 'string' && value.trim()) {
        return value.trim()
      }
    }
  }
  return null
}

export async function request<T>(input: string, options: RequestOptions = {}): Promise<T> {
  const { parseAs = 'json', headers, ...init } = options

  let response: Response
  try {
    response = await fetch(input, {
      ...init,
      headers,
    })
  } catch (error) {
    if (isAbortError(error)) throw error
    throw new ApiError({
      kind: 'network',
      message: 'Не удалось связаться с сервером. Проверьте подключение и попробуйте еще раз.',
      details: error,
    })
  }

  const body = await readResponseBody(response)

  if (!response.ok) {
    throw new ApiError({
      kind: 'http',
      status: response.status,
      statusText: response.statusText,
      message: extractErrorMessage(body) ?? buildFallbackMessage(response.status, response.statusText),
      details: body,
    })
  }

  if (parseAs === 'text') {
    return String(body ?? '') as T
  }

  if (body === null) {
    return null as T
  }

  return body as T
}

export async function requestBlob(input: string, options: RequestInit = {}): Promise<Blob> {
  let response: Response
  try {
    response = await fetch(input, options)
  } catch (error) {
    if (isAbortError(error)) throw error
    throw new ApiError({
      kind: 'network',
      message: 'Не удалось связаться с сервером. Проверьте подключение и попробуйте еще раз.',
      details: error,
    })
  }

  if (!response.ok) {
    const body = await readResponseBody(response)
    throw new ApiError({
      kind: 'http',
      status: response.status,
      statusText: response.statusText,
      message: extractErrorMessage(body) ?? buildFallbackMessage(response.status, response.statusText),
      details: body,
    })
  }

  return response.blob()
}

export interface RequestProgress {
  loaded: number
  total: number | null
}

export async function requestBlobWithProgress(
  input: string,
  options: RequestInit & { onProgress?: (progress: RequestProgress) => void } = {},
): Promise<Blob> {
  const { onProgress, ...init } = options
  let response: Response
  try {
    response = await fetch(input, init)
  } catch (error) {
    if (isAbortError(error)) throw error
    throw new ApiError({
      kind: 'network',
      message: 'Не удалось связаться с сервером. Проверьте подключение и попробуйте еще раз.',
      details: error,
    })
  }

  if (!response.ok) {
    const body = await readResponseBody(response)
    throw new ApiError({
      kind: 'http',
      status: response.status,
      statusText: response.statusText,
      message: extractErrorMessage(body) ?? buildFallbackMessage(response.status, response.statusText),
      details: body,
    })
  }

  const contentLength = response.headers.get('content-length')
  const parsedTotal = contentLength == null ? null : Number.parseInt(contentLength, 10)
  const total = parsedTotal != null && Number.isFinite(parsedTotal) && parsedTotal >= 0 ? parsedTotal : null
  const contentType = response.headers.get('content-type') ?? 'application/octet-stream'
  onProgress?.({ loaded: 0, total })

  if (!response.body) {
    const blob = await response.blob()
    onProgress?.({ loaded: blob.size, total: total ?? blob.size })
    return blob
  }

  const reader = response.body.getReader()
  const chunks: Uint8Array[] = []
  let loaded = 0
  try {
    while (true) {
      const { done, value } = await reader.read()
      if (done) break
      if (!value) continue
      chunks.push(value)
      loaded += value.byteLength
      onProgress?.({ loaded, total })
    }
  } catch (error) {
    void reader.cancel().catch(() => undefined)
    throw error
  }

  return new Blob(chunks as BlobPart[], { type: contentType })
}

export async function requestNullable<T>(input: string, options: RequestOptions = {}): Promise<T | null> {
  try {
    return await request<T>(input, options)
  } catch (error) {
    if (error instanceof ApiError && error.status === 404) {
      return null
    }
    throw error
  }
}

export function authHeaders(token: string, headers?: HeadersInit): HeadersInit {
  return {
    Authorization: `Bearer ${token}`,
    ...headers,
  }
}

export function toDisplayError(error: unknown, fallback: string): string {
  if (error instanceof ApiError) {
    return error.message || buildFallbackMessage(error.status, error.statusText)
  }
  if (error instanceof Error && error.message) {
    return error.message
  }
  return fallback
}
