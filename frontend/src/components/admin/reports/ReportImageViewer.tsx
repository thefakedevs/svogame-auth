import { useCallback, useEffect, useRef, useState, type MouseEvent as ReactMouseEvent, type PointerEvent, type WheelEvent } from 'react'
import AppPortal from '../../../shared/ui/portal/AppPortal'
import { ReportIcon } from './ReportIcons'
import type { ReportImageGallery } from './reportImages'
import { canCompareReportGalleries } from './reportImageUtils'
import {
  fitScale,
  panTransform,
  resetViewerTransform,
  zoomTransformAtPoint,
  type ViewerPoint,
  type ViewerTransform,
} from './viewerGeometry'

interface DragState {
  pane: number
  clientX: number
  clientY: number
  transform: ViewerTransform
}

const INITIAL_TRANSFORMS: [ViewerTransform, ViewerTransform] = [
  resetViewerTransform(),
  resetViewerTransform(),
]

function isEditableTarget(target: EventTarget | null) {
  if (!(target instanceof HTMLElement)) return false
  return target.isContentEditable || ['INPUT', 'TEXTAREA', 'SELECT'].includes(target.tagName)
}

export default function ReportImageViewer({
  galleries,
  initialParticipant,
  initialImage,
  initialCompare,
  onClose,
}: {
  galleries: [ReportImageGallery, ReportImageGallery]
  initialParticipant: 0 | 1
  initialImage: number
  initialCompare: boolean
  onClose: () => void
}) {
  const [participantIndex, setParticipantIndex] = useState<0 | 1>(initialParticipant)
  const [imageIndex, setImageIndex] = useState(initialImage)
  const [compare, setCompare] = useState(initialCompare)
  const [synchronized, setSynchronized] = useState(true)
  const [transforms, setTransforms] = useState<[ViewerTransform, ViewerTransform]>(INITIAL_TRANSFORMS)
  const [fitMode, setFitMode] = useState(true)
  const paneRefs = useRef<Array<HTMLDivElement | null>>([])
  const drag = useRef<DragState | null>(null)
  const closeRef = useRef<HTMLButtonElement>(null)

  const compareAvailable = canCompareReportGalleries(galleries)
  const activeGallery = galleries[participantIndex]
  const activeImages = activeGallery.images
  const activeImage = activeImages[Math.min(imageIndex, Math.max(0, activeImages.length - 1))]
  const activeTransform = transforms[participantIndex]

  useEffect(() => {
    if (compare && !compareAvailable) setCompare(false)
  }, [compare, compareAvailable])

  useEffect(() => {
    const previousBody = document.body.style.overflow
    const previousRoot = document.documentElement.style.overflow
    document.body.style.overflow = 'hidden'
    document.documentElement.style.overflow = 'hidden'
    closeRef.current?.focus()
    return () => {
      document.body.style.overflow = previousBody
      document.documentElement.style.overflow = previousRoot
    }
  }, [])

  const updateTransform = (pane: number, next: ViewerTransform) => {
    setFitMode(false)
    setTransforms((current) => {
      if (compare && synchronized) return [next, next]
      const updated: [ViewerTransform, ViewerTransform] = [...current]
      updated[pane] = next
      return updated
    })
  }

  const calculateFit = useCallback((pane: number) => {
    const container = paneRefs.current[pane]
    const image = container?.querySelector('img')
    if (!container || !image) return 1
    return fitScale(image.naturalWidth, image.naturalHeight, container.clientWidth, container.clientHeight)
  }, [])

  const resetToFit = useCallback((pane: number) => {
    const scale = compare && synchronized
      ? Math.min(calculateFit(0), calculateFit(1))
      : calculateFit(pane)
    const next = resetViewerTransform(scale)
    setFitMode(true)
    setTransforms((current) => {
      if (compare && synchronized) return [next, next]
      const updated: [ViewerTransform, ViewerTransform] = [...current]
      updated[pane] = next
      return updated
    })
  }, [calculateFit, compare, synchronized])

  const resetAllToFit = useCallback(() => {
    resetToFit(0)
    resetToFit(1)
  }, [resetToFit])

  useEffect(() => {
    setFitMode(true)
    const frame = window.requestAnimationFrame(resetAllToFit)
    const onResize = () => resetAllToFit()
    window.addEventListener('resize', onResize)
    return () => {
      window.cancelAnimationFrame(frame)
      window.removeEventListener('resize', onResize)
    }
  }, [activeImage?.id, compare, synchronized, resetAllToFit])

  const switchParticipant = (pane: 0 | 1) => {
    setParticipantIndex(pane)
    setImageIndex(0)
    setTransforms(INITIAL_TRANSFORMS)
    setFitMode(true)
  }

  const switchImage = (direction: -1 | 1) => {
    if (activeImages.length < 2) return
    setImageIndex((current) => (current + direction + activeImages.length) % activeImages.length)
    setTransforms(INITIAL_TRANSFORMS)
    setFitMode(true)
  }

  const zoom = (pane: number, nextScale: number, point: ViewerPoint = { x: 0, y: 0 }) => {
    updateTransform(pane, zoomTransformAtPoint(transforms[pane], nextScale, point))
  }

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (isEditableTarget(event.target)) return
      if (event.key === 'Escape') {
        event.preventDefault()
        onClose()
        return
      }
      if (event.key === 'ArrowLeft' || event.key === 'ArrowRight') {
        event.preventDefault()
        switchImage(event.key === 'ArrowLeft' ? -1 : 1)
        return
      }
      if (event.key === 'ArrowUp' || event.key === 'ArrowDown') {
        event.preventDefault()
        switchParticipant(participantIndex === 0 ? 1 : 0)
        return
      }
      if (event.key === '+' || event.key === '=') {
        event.preventDefault()
        zoom(participantIndex, activeTransform.scale * 1.2)
        return
      }
      if (event.key === '-') {
        event.preventDefault()
        zoom(participantIndex, activeTransform.scale / 1.2)
        return
      }
      if (event.key === '0') {
        event.preventDefault()
        resetToFit(participantIndex)
        return
      }
      if (event.key === '1') {
        event.preventDefault()
        updateTransform(participantIndex, resetViewerTransform(1))
      }
    }
    window.addEventListener('keydown', onKeyDown)
    return () => window.removeEventListener('keydown', onKeyDown)
  })

  const wheel = (event: WheelEvent<HTMLDivElement>, pane: number) => {
    event.preventDefault()
    const rect = event.currentTarget.getBoundingClientRect()
    const point = {
      x: event.clientX - rect.left - rect.width / 2,
      y: event.clientY - rect.top - rect.height / 2,
    }
    zoom(pane, transforms[pane].scale * Math.exp(-event.deltaY * 0.0015), point)
  }

  const pointerDown = (event: PointerEvent<HTMLDivElement>, pane: number) => {
    if (event.button !== 0 || transforms[pane].scale <= 1.05) return
    event.currentTarget.setPointerCapture(event.pointerId)
    drag.current = {
      pane,
      clientX: event.clientX,
      clientY: event.clientY,
      transform: transforms[pane],
    }
  }

  const pointerMove = (event: PointerEvent<HTMLDivElement>, pane: number) => {
    const current = drag.current
    if (!current || current.pane !== pane) return
    updateTransform(pane, panTransform(current.transform, {
      x: event.clientX - current.clientX,
      y: event.clientY - current.clientY,
    }))
  }

  const pointerUp = (event: PointerEvent<HTMLDivElement>, pane: number) => {
    if (drag.current?.pane === pane) drag.current = null
    if (event.currentTarget.hasPointerCapture(event.pointerId)) {
      event.currentTarget.releasePointerCapture(event.pointerId)
    }
  }

  const doubleClick = (event: ReactMouseEvent<HTMLDivElement>, pane: number) => {
    event.preventDefault()
    if (transforms[pane].scale > 1.05) {
      resetToFit(pane)
      return
    }
    const rect = event.currentTarget.getBoundingClientRect()
    zoom(pane, 2.5, {
      x: event.clientX - rect.left - rect.width / 2,
      y: event.clientY - rect.top - rect.height / 2,
    })
  }

  const renderPane = (pane: 0 | 1) => {
    const gallery = galleries[pane]
    const images = gallery.images
    const image = images[Math.min(imageIndex, Math.max(0, images.length - 1))]
    const transform = transforms[pane]
    return (
      <div
        className="reports-viewer-pane"
        ref={(element) => { paneRefs.current[pane] = element }}
        onWheel={(event) => wheel(event, pane)}
        onPointerDown={(event) => pointerDown(event, pane)}
        onPointerMove={(event) => pointerMove(event, pane)}
        onPointerUp={(event) => pointerUp(event, pane)}
        onPointerCancel={(event) => pointerUp(event, pane)}
        onDoubleClick={(event) => doubleClick(event, pane)}
      >
        {image ? (
          <>
            <div className="reports-viewer-pane-label">
              <strong>{gallery.participant.nickname}</strong>
              <span>{pane === 0 ? 'Автор' : 'Указанный игрок'} · {Math.min(imageIndex, images.length - 1) + 1}/{images.length}</span>
            </div>
            {image.src ? (
              <img
                className="reports-viewer-image"
                src={image.src}
                alt={`Скриншот ${image.nickname}`}
                draggable={false}
                onLoad={() => { if (fitMode) resetToFit(pane) }}
                style={{
                  transform: `translate(-50%, -50%) translate(${transform.x}px, ${transform.y}px) scale(${transform.scale})`,
                }}
              />
            ) : (
              <div className="reports-viewer-message">
                {image.loading ? 'Загрузка изображения…' : image.error || 'Изображение недоступно'}
                {image.error ? <button type="button" className="btn btn-sm" onClick={image.retry}>Повторить загрузку</button> : null}
              </div>
            )}
          </>
        ) : <div className="reports-viewer-message">Снимок недоступен</div>}
      </div>
    )
  }

  return (
    <AppPortal>
      <div className="reports-viewer" role="dialog" aria-modal="true" aria-label="Просмотр скриншотов">
        <header className="reports-viewer-toolbar">
          <div className="reports-viewer-participants" aria-label="Участник">
            {galleries.map((gallery, index) => (
              <button
                type="button"
                key={gallery.participant.participantId}
                className={participantIndex === index ? 'is-active' : ''}
                onClick={() => switchParticipant(index as 0 | 1)}
              >
                {index === 0 ? 'Автор' : 'Указанный игрок'}: {gallery.participant.nickname}
              </button>
            ))}
          </div>
          <div className="reports-viewer-actions">
            <button
              type="button"
              className={compare ? 'is-active' : ''}
              disabled={!compareAvailable}
              title={compareAvailable ? 'Сравнить снимки двух игроков' : 'Для сравнения нужны оба доступных изображения'}
              onClick={() => setCompare((value) => !value)}
            >
              <ReportIcon name="columns" size={16} /> Сравнить
            </button>
            {compare ? (
              <button
                type="button"
                className={synchronized ? 'is-active' : ''}
                aria-pressed={synchronized}
                onClick={() => setSynchronized((value) => !value)}
                title="Синхронное масштабирование и перемещение"
              >
                <ReportIcon name="sync" size={16} /> {synchronized ? 'Синхронно' : 'Независимо'}
              </button>
            ) : null}
            <button type="button" aria-label="Уменьшить" onClick={() => zoom(participantIndex, activeTransform.scale / 1.2)}>
              <ReportIcon name="minus" size={17} />
            </button>
            <span className="reports-viewer-scale">{Math.round(activeTransform.scale * 100)}%</span>
            <button type="button" aria-label="Увеличить" onClick={() => zoom(participantIndex, activeTransform.scale * 1.2)}>
              <ReportIcon name="plus" size={17} />
            </button>
            <button type="button" onClick={() => updateTransform(participantIndex, resetViewerTransform(1))}>100%</button>
            <button type="button" onClick={() => resetToFit(participantIndex)}>
              <ReportIcon name="fit" size={16} /> Вписать
            </button>
            <button ref={closeRef} type="button" aria-label="Закрыть" onClick={onClose}>
              <ReportIcon name="close" size={19} />
            </button>
          </div>
        </header>

        <div className={`reports-viewer-stage ${compare ? 'is-compare' : ''}`}>
          {compare ? <>{renderPane(0)}{renderPane(1)}</> : renderPane(participantIndex)}
        </div>

        <footer className="reports-viewer-footer">
          <button type="button" disabled={activeImages.length < 2} onClick={() => switchImage(-1)} aria-label="Предыдущий скриншот">
            <ReportIcon name="left" size={18} />
          </button>
          <span>{activeImage?.nickname ?? activeGallery.participant.nickname}</span>
          <button type="button" disabled={activeImages.length < 2} onClick={() => switchImage(1)} aria-label="Следующий скриншот">
            <ReportIcon name="right" size={18} />
          </button>
        </footer>
      </div>
    </AppPortal>
  )
}
