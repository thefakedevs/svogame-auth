import { useEffect, useRef, useState, type ReactNode } from 'react'
import toast from 'react-hot-toast'
import { ReportIcon } from './ReportIcons'

async function writeClipboard(value: string) {
  if (navigator.clipboard?.writeText) {
    await navigator.clipboard.writeText(value)
    return
  }

  const textarea = document.createElement('textarea')
  textarea.value = value
  textarea.style.position = 'fixed'
  textarea.style.opacity = '0'
  document.body.appendChild(textarea)
  textarea.select()
  const copied = document.execCommand('copy')
  textarea.remove()
  if (!copied) throw new Error('Clipboard is unavailable')
}

export default function CopyButton({
  value,
  label,
  children,
  className = '',
}: {
  value: string
  label: string
  children?: ReactNode
  className?: string
}) {
  const [copied, setCopied] = useState(false)
  const timer = useRef<number | null>(null)

  useEffect(() => () => {
    if (timer.current != null) window.clearTimeout(timer.current)
  }, [])

  const copy = async () => {
    try {
      await writeClipboard(value)
      setCopied(true)
      toast.success('Скопировано')
      if (timer.current != null) window.clearTimeout(timer.current)
      timer.current = window.setTimeout(() => setCopied(false), 1600)
    } catch {
      toast.error('Не удалось скопировать')
    }
  }

  return (
    <button
      type="button"
      className={`reports-copy-button ${className}`}
      title={`Скопировать ${label}`}
      aria-label={`Скопировать ${label}`}
      onClick={(event) => {
        event.preventDefault()
        event.stopPropagation()
        void copy()
      }}
    >
      <ReportIcon name={copied ? 'check' : 'copy'} size={15} />
      {children}
    </button>
  )
}
