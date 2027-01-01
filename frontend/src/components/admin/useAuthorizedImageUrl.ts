import { useCallback, useEffect, useState } from 'react'
import { getAdminLittlemiceBinaryContent } from '../../api/littlemice'
import { isAbortError } from '../../api/http'
import { getReportImageErrorMessage } from './reportImageError'

export default function useAuthorizedImageUrl(token: string, url: string | null) {
  const [retryKey, setRetryKey] = useState(0)
  const [loadedImage, setLoadedImage] = useState<{ sourceUrl: string; objectUrl: string } | null>(null)
  const [loadError, setLoadError] = useState<{ sourceUrl: string; message: string } | null>(null)

  useEffect(() => {
    setLoadedImage(null)
    setLoadError(null)
    if (!url) return

    let cancelled = false
    let nextObjectUrl: string | null = null
    const controller = new AbortController()
    const run = async () => {
      try {
        const blob = await getAdminLittlemiceBinaryContent(token, url, controller.signal)
        if (cancelled || controller.signal.aborted) return
        nextObjectUrl = URL.createObjectURL(blob)
        setLoadedImage({ sourceUrl: url, objectUrl: nextObjectUrl })
      } catch (cause) {
        if (!cancelled && !controller.signal.aborted && !isAbortError(cause)) {
          setLoadError({
            sourceUrl: url,
            message: getReportImageErrorMessage(cause),
          })
        }
      }
    }
    void run()
    return () => {
      cancelled = true
      controller.abort()
      if (nextObjectUrl) URL.revokeObjectURL(nextObjectUrl)
    }
  }, [retryKey, token, url])

  const retry = useCallback(() => setRetryKey((current) => current + 1), [])

  return {
    objectUrl: url && loadedImage?.sourceUrl === url ? loadedImage.objectUrl : null,
    error: url && loadError?.sourceUrl === url ? loadError.message : '',
    retry,
  }
}
