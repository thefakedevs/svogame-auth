export const MIN_VIEWER_SCALE = 0.25
export const MAX_VIEWER_SCALE = 8

export interface ViewerPoint {
  x: number
  y: number
}

export interface ViewerTransform {
  scale: number
  x: number
  y: number
}

export function clampScale(scale: number) {
  if (Number.isNaN(scale)) return 1
  return Math.min(MAX_VIEWER_SCALE, Math.max(MIN_VIEWER_SCALE, scale))
}

export function zoomTransformAtPoint(
  current: ViewerTransform,
  nextScale: number,
  point: ViewerPoint,
): ViewerTransform {
  const scale = clampScale(nextScale)
  const imageX = (point.x - current.x) / current.scale
  const imageY = (point.y - current.y) / current.scale

  return {
    scale,
    x: point.x - imageX * scale,
    y: point.y - imageY * scale,
  }
}

export function panTransform(current: ViewerTransform, delta: ViewerPoint): ViewerTransform {
  return {
    ...current,
    x: current.x + delta.x,
    y: current.y + delta.y,
  }
}

export function fitScale(
  naturalWidth: number,
  naturalHeight: number,
  containerWidth: number,
  containerHeight: number,
) {
  const dimensions = [naturalWidth, naturalHeight, containerWidth, containerHeight]
  if (dimensions.some((value) => !Number.isFinite(value) || value <= 0)) return 1

  return clampScale(Math.min(
    containerWidth / naturalWidth,
    containerHeight / naturalHeight,
  ))
}

export function resetViewerTransform(scale = 1): ViewerTransform {
  return {
    scale: clampScale(scale),
    x: 0,
    y: 0,
  }
}
