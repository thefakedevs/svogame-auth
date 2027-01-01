import type { ReportDetailView, ReportParticipantRole, ReportParticipantView } from '../../../api/reports'
import useAuthorizedImageUrl from '../useAuthorizedImageUrl'

export interface ReportImageAsset {
  id: string
  role: ReportParticipantRole
  nickname: string
  index: number
  sourceUrl: string | null
  src: string | null
  loading: boolean
  error: string
  retry: () => void
}

export interface ReportImageGallery {
  participant: ReportParticipantView
  images: ReportImageAsset[]
}

interface AuthorizedImageState {
  objectUrl: string | null
  error: string
  retry: () => void
}

function imageAsset(
  participant: ReportParticipantView,
  index: number,
  sourceUrl: string | null,
  image: AuthorizedImageState,
): ReportImageAsset {
  return {
    id: `${participant.participantId}:${index}`,
    role: participant.role,
    nickname: participant.nickname,
    index,
    sourceUrl,
    src: image.objectUrl,
    loading: Boolean(sourceUrl && !image.objectUrl && !image.error),
    error: image.error,
    retry: image.retry,
  }
}

export { canCompareReportGalleries } from './reportImageUtils'

export function useReportImageGalleries(
  token: string,
  report: ReportDetailView,
): [ReportImageGallery, ReportImageGallery] {
  const [reporter, reported] = report.participants
  const reporterFirst = useAuthorizedImageUrl(token, reporter.screenshotUrl)
  const reporterSecond = useAuthorizedImageUrl(token, reporter.screenshot2Url ?? null)
  const reportedFirst = useAuthorizedImageUrl(token, reported.screenshotUrl)
  const reportedSecond = useAuthorizedImageUrl(token, reported.screenshot2Url ?? null)

  return [
    {
      participant: reporter,
      images: [
        imageAsset(reporter, 0, reporter.screenshotUrl, reporterFirst),
        imageAsset(reporter, 1, reporter.screenshot2Url ?? null, reporterSecond),
      ].filter((image) => image.sourceUrl),
    },
    {
      participant: reported,
      images: [
        imageAsset(reported, 0, reported.screenshotUrl, reportedFirst),
        imageAsset(reported, 1, reported.screenshot2Url ?? null, reportedSecond),
      ].filter((image) => image.sourceUrl),
    },
  ]
}
