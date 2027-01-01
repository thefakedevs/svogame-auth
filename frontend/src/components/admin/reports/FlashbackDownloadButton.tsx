import { useEffect, useState, type ReactNode } from 'react'
import { isAbortError, toDisplayError } from '../../../api/http'
import type {
  AdminReportsDataSource,
  ReportDownloadProgress,
  ReportFlashbackView,
} from '../../../api/reports'
import { createLatestTaskGate } from './latestTaskGate'
import { ReportIcon } from './ReportIcons'
import {
  canDownloadFlashback,
  flashbackDownloadName,
  formatFileSize,
} from './reportPresentation'

export default function FlashbackDownloadButton({
  token,
  source,
  reportId,
  flashback,
  compact = false,
  confirmReady,
  fallback = null,
  onCompleted,
}: {
  token: string
  source: AdminReportsDataSource
  reportId: string
  flashback: ReportFlashbackView
  compact?: boolean
  confirmReady?: (signal: AbortSignal) => Promise<boolean>
  fallback?: ReactNode
  onCompleted?: () => void
}) {
  const [isDownloading, setIsDownloading] = useState(false)
  const [downloadError, setDownloadError] = useState('')
  const [progress, setProgress] = useState<ReportDownloadProgress>({ loaded: 0, total: null })
  const [downloadGate] = useState(createLatestTaskGate)
  const downloadFlashback = source.downloadFlashback?.bind(source)
  const canDownload = canDownloadFlashback(flashback, Boolean(downloadFlashback))

  useEffect(() => {
    downloadGate.invalidate()
    setIsDownloading(false)
    setDownloadError('')
    setProgress({ loaded: 0, total: null })
    return () => downloadGate.invalidate()
  }, [downloadGate, reportId, source, token])

  if (!canDownload) return fallback

  const download = async () => {
    if (!downloadFlashback || downloadGate.isLocked()) return
    setIsDownloading(true)
    setDownloadError('')
    setProgress({ loaded: 0, total: flashback.sizeBytes ?? null })
    const result = await downloadGate.run(async (signal) => {
      if (confirmReady && !await confirmReady(signal)) {
        throw new Error('Реплей ещё не подтверждён.')
      }
      return downloadFlashback(token, reportId, signal, (nextProgress) => {
        if (!signal.aborted) setProgress(nextProgress)
      })
    })
    if (result.status === 'stale' || result.status === 'locked') return
    if (result.status === 'error') {
      if (!isAbortError(result.error)) {
        setDownloadError(toDisplayError(result.error, 'Не удалось скачать реплей.'))
      }
      setIsDownloading(false)
      return
    }

    try {
      const objectUrl = URL.createObjectURL(result.value)
      const link = document.createElement('a')
      try {
        link.href = objectUrl
        link.download = flashbackDownloadName(reportId)
        document.body.appendChild(link)
        link.click()
        onCompleted?.()
      } finally {
        link.remove()
        window.setTimeout(() => URL.revokeObjectURL(objectUrl), 0)
      }
    } catch (cause) {
      setDownloadError(toDisplayError(cause, 'Не удалось сохранить реплей.'))
    } finally {
      setIsDownloading(false)
    }
  }

  const percent = progress.total != null && progress.total > 0
    ? Math.min(100, Math.round(progress.loaded / progress.total * 100))
    : null
  const progressLabel = percent != null
    ? `${percent}%`
    : formatFileSize(progress.loaded)
  const sizeLabel = formatFileSize(flashback.sizeBytes)

  return (
    <span className="reports-download" onClick={(event) => event.stopPropagation()}>
      <button
        type="button"
        className={`reports-download-button ${compact ? 'is-compact' : ''}`}
        disabled={isDownloading}
        title={`До 2 минут до жалобы и 1 минуты после${sizeLabel ? ` · ${sizeLabel}` : ''}`}
        onClick={(event) => {
          event.preventDefault()
          event.stopPropagation()
          void download()
        }}
      >
        <ReportIcon name="download" size={compact ? 15 : 17} />
        <span>{isDownloading ? 'Скачивание…' : downloadError ? 'Повторить' : compact ? 'Скачать' : 'Скачать реплей'}</span>
        {isDownloading && progressLabel ? <span className="reports-download-progress">{progressLabel}</span> : null}
      </button>
      {downloadError ? <span className="reports-download-error" role="alert">{downloadError}</span> : null}
    </span>
  )
}
