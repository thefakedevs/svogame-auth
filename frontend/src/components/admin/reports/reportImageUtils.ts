export interface ReportImageComparisonGallery {
  images: Array<{ src: string | null }>
}

export function canCompareReportGalleries(galleries: readonly ReportImageComparisonGallery[]) {
  return galleries.length >= 2
    && galleries[0].images.some((image) => Boolean(image.src))
    && galleries[1].images.some((image) => Boolean(image.src))
}
