import type { ReactNode, SVGProps } from 'react'

export type ReportIconName =
  | 'refresh'
  | 'search'
  | 'download'
  | 'clock'
  | 'check'
  | 'close'
  | 'alert'
  | 'minus'
  | 'plus'
  | 'fit'
  | 'left'
  | 'right'
  | 'copy'
  | 'external'
  | 'image'
  | 'users'
  | 'sync'
  | 'eye'
  | 'columns'
  | 'file'

const ICON_PATHS: Record<ReportIconName, ReactNode> = {
  refresh: <><path d="M20 6v5h-5" /><path d="M18.5 16a8 8 0 1 1 .7-7.8L20 11" /></>,
  search: <><circle cx="11" cy="11" r="7" /><path d="m20 20-4-4" /></>,
  download: <><path d="M12 3v12" /><path d="m7 10 5 5 5-5" /><path d="M5 21h14" /></>,
  clock: <><circle cx="12" cy="12" r="9" /><path d="M12 7v5l3 2" /></>,
  check: <path d="m5 12 4 4L19 6" />,
  close: <><path d="m6 6 12 12" /><path d="M18 6 6 18" /></>,
  alert: <><path d="M12 3 2.8 20h18.4L12 3Z" /><path d="M12 9v5" /><path d="M12 17h.01" /></>,
  minus: <path d="M5 12h14" />,
  plus: <><path d="M5 12h14" /><path d="M12 5v14" /></>,
  fit: <><path d="M8 3H3v5" /><path d="m3 3 6 6" /><path d="M16 3h5v5" /><path d="m21 3-6 6" /><path d="M8 21H3v-5" /><path d="m3 21 6-6" /><path d="M16 21h5v-5" /><path d="m21 21-6-6" /></>,
  left: <path d="m15 18-6-6 6-6" />,
  right: <path d="m9 18 6-6-6-6" />,
  copy: <><rect x="8" y="8" width="12" height="12" rx="1" /><path d="M16 8V4H4v12h4" /></>,
  external: <><path d="M14 4h6v6" /><path d="m20 4-9 9" /><path d="M18 13v7H4V6h7" /></>,
  image: <><rect x="3" y="4" width="18" height="16" rx="1" /><circle cx="9" cy="10" r="2" /><path d="m3 17 5-5 4 4 3-3 6 6" /></>,
  users: <><circle cx="9" cy="8" r="3" /><path d="M3 20v-2a6 6 0 0 1 12 0v2" /><path d="M16 5a3 3 0 0 1 0 6" /><path d="M17 14a5 5 0 0 1 4 5v1" /></>,
  sync: <><path d="M20 7h-6V1" /><path d="M20 7a8 8 0 0 0-14-2" /><path d="M4 17h6v6" /><path d="M4 17a8 8 0 0 0 14 2" /></>,
  eye: <><path d="M2 12s3.5-6 10-6 10 6 10 6-3.5 6-10 6S2 12 2 12Z" /><circle cx="12" cy="12" r="2.5" /></>,
  columns: <><rect x="3" y="4" width="18" height="16" rx="1" /><path d="M12 4v16" /></>,
  file: <><path d="M6 2h8l4 4v16H6z" /><path d="M14 2v5h5" /><path d="M9 13h6" /><path d="M9 17h6" /></>,
}

export function ReportIcon({
  name,
  size = 18,
  ...props
}: { name: ReportIconName; size?: number } & SVGProps<SVGSVGElement>) {
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.8"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
      {...props}
    >
      {ICON_PATHS[name]}
    </svg>
  )
}
