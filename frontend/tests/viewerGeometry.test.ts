import assert from 'node:assert/strict'
import test from 'node:test'
import {
  MAX_VIEWER_SCALE,
  MIN_VIEWER_SCALE,
  clampScale,
  fitScale,
  panTransform,
  resetViewerTransform,
  zoomTransformAtPoint,
  type ViewerTransform,
} from '../src/components/admin/reports/viewerGeometry.js'

function imagePointAtViewerPoint(transform: ViewerTransform, point: { x: number; y: number }) {
  return {
    x: (point.x - transform.x) / transform.scale,
    y: (point.y - transform.y) / transform.scale,
  }
}

test('clampScale ограничивает масштаб видимыми пределами', () => {
  assert.equal(clampScale(0.01), MIN_VIEWER_SCALE)
  assert.equal(clampScale(0.5), 0.5)
  assert.equal(clampScale(100), MAX_VIEWER_SCALE)
  assert.equal(clampScale(Number.POSITIVE_INFINITY), MAX_VIEWER_SCALE)
  assert.equal(clampScale(Number.NEGATIVE_INFINITY), MIN_VIEWER_SCALE)
  assert.equal(clampScale(Number.NaN), 1)
})

test('zoom сохраняет точку изображения под курсором и не мутирует current', () => {
  const current = { scale: 2, x: 40, y: -20 }
  const cursor = { x: 300, y: 200 }
  const before = imagePointAtViewerPoint(current, cursor)
  const zoomed = zoomTransformAtPoint(current, 4, cursor)
  const after = imagePointAtViewerPoint(zoomed, cursor)

  assert.ok(Math.abs(after.x - before.x) < 1e-10)
  assert.ok(Math.abs(after.y - before.y) < 1e-10)
  assert.deepEqual(zoomed, { scale: 4, x: -220, y: -240 })
  assert.deepEqual(current, { scale: 2, x: 40, y: -20 })
})

test('zoom использует clamped scale и сохраняет курсорную точку при уменьшении', () => {
  const current = { scale: 4, x: -220, y: -240 }
  const cursor = { x: 300, y: 200 }
  const before = imagePointAtViewerPoint(current, cursor)
  const zoomed = zoomTransformAtPoint(current, 100, cursor)

  assert.equal(zoomed.scale, MAX_VIEWER_SCALE)
  const after = imagePointAtViewerPoint(zoomed, cursor)
  assert.ok(Math.abs(after.x - before.x) < 1e-10)
  assert.ok(Math.abs(after.y - before.y) < 1e-10)

  const zoomedOut = zoomTransformAtPoint(zoomed, 0.01, cursor)
  assert.equal(zoomedOut.scale, MIN_VIEWER_SCALE)
})

test('pan переносит только координаты и возвращает новый transform', () => {
  const current = { scale: 2, x: 10, y: 20 }
  const panned = panTransform(current, { x: 15, y: -5 })

  assert.deepEqual(panned, { scale: 2, x: 25, y: 15 })
  assert.notEqual(panned, current)
  assert.deepEqual(current, { scale: 2, x: 10, y: 20 })
})

test('fitScale повторяет object-fit contain для landscape, portrait и upscaling', () => {
  assert.equal(fitScale(1600, 900, 800, 800), 0.5)
  assert.equal(fitScale(900, 1600, 800, 800), 0.5)
  assert.equal(fitScale(1600, 900, 400, 800), 0.25)
  assert.equal(fitScale(100, 50, 400, 400), 4)
  assert.equal(fitScale(100, 100, 200, 100), 1)
})

test('fitScale уважает пределы viewer и безопасно обрабатывает пустые размеры', () => {
  assert.equal(fitScale(10000, 10000, 100, 100), MIN_VIEWER_SCALE)
  assert.equal(fitScale(1, 1, 10000, 10000), MAX_VIEWER_SCALE)
  assert.equal(fitScale(0, 100, 800, 600), 1)
  assert.equal(fitScale(100, 100, 0, 600), 1)
  assert.equal(fitScale(Number.NaN, 100, 800, 600), 1)
})

test('double-click reset очищает zoom и pan, а повторный reset идемпотентен', () => {
  const fittedScale = fitScale(1600, 900, 800, 800)
  const fitted = resetViewerTransform(fittedScale)
  const zoomed = zoomTransformAtPoint(fitted, 3, { x: 270, y: 180 })
  const moved = panTransform(zoomed, { x: 35, y: -50 })
  const doubleClickReset = () => resetViewerTransform(fittedScale)

  const firstClick = doubleClickReset()
  const secondClick = doubleClickReset()

  assert.deepEqual(firstClick, { scale: 0.5, x: 0, y: 0 })
  assert.deepEqual(secondClick, firstClick)
  assert.notEqual(secondClick, firstClick)
  assert.deepEqual(moved, { scale: 3, x: -1315, y: -950 })
  assert.deepEqual(fitted, { scale: 0.5, x: 0, y: 0 })
})
