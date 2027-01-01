import { useState } from 'react'
import type { ReportImageGallery } from './reportImages'
import { ReportIcon } from './ReportIcons'

export default function ReportScreenshotGallery({
  gallery,
  onOpen,
}: {
  gallery: ReportImageGallery
  onOpen: (imageIndex: number) => void
}) {
  const [selectedIndex, setSelectedIndex] = useState(0)
  const { participant, images } = gallery
  const selected = images[Math.min(selectedIndex, Math.max(0, images.length - 1))]
  const selectedPosition = selected ? images.indexOf(selected) : -1

  if (participant.materialsHidden) {
    return <div className="reports-screenshot-empty">Материалы скрыты: проверка не подтверждена.</div>
  }
  if (!selected) {
    return <div className="reports-screenshot-empty">Снимок недоступен</div>
  }

  return (
    <div className="reports-screenshot-gallery">
      <button
        type="button"
        className="reports-screenshot-preview"
        disabled={!selected.src}
        onClick={() => onOpen(selectedPosition)}
        aria-label={`Открыть скриншот ${selected.nickname}`}
      >
        <span className={`reports-screenshot-frame ${selected.error ? 'has-error' : ''}`}>
          {selected.src ? <img src={selected.src} alt={`Скриншот ${selected.nickname}`} /> : null}
          {selected.loading ? <span className="reports-screenshot-loading">Загрузка изображения…</span> : null}
          {selected.error ? <span className="reports-screenshot-error">{selected.error}</span> : null}
          {selected.src ? (
            <span className="reports-screenshot-zoom" aria-hidden="true">
              <ReportIcon name="eye" size={22} />
              <span>Открыть</span>
            </span>
          ) : null}
        </span>
      </button>

      {selected.error ? (
        <button type="button" className="reports-text-button" onClick={selected.retry}>Повторить загрузку</button>
      ) : null}

      {images.length > 1 ? (
        <div className="reports-screenshot-thumbnails" aria-label="Скриншоты участника">
          {images.map((image, index) => (
            <button
              type="button"
              key={image.id}
              className={index === selectedPosition ? 'is-active' : ''}
              onClick={() => setSelectedIndex(index)}
              aria-label={`Показать скриншот ${index + 1}`}
              aria-pressed={index === selectedPosition}
            >
              {image.src ? <img src={image.src} alt="" /> : <ReportIcon name="image" size={18} />}
              <span>{index + 1}</span>
            </button>
          ))}
        </div>
      ) : null}
    </div>
  )
}
