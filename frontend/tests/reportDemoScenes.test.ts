import assert from 'node:assert/strict'
import test from 'node:test'
import { createDemoSceneUrl } from '../src/components/admin/reports/reportDemoScenes.js'

function decodeScene(url: string) {
  assert.match(url, /^data:image\/svg\+xml,/)
  return decodeURIComponent(url.slice(url.indexOf(',') + 1))
}

test('demo scene URL детерминирован и содержит все элементы игровой сцены', () => {
  const url = createDemoSceneUrl(42, 'Деревня')
  assert.equal(url, createDemoSceneUrl(42, 'Деревня'))

  const svg = decodeScene(url)
  assert.match(svg, /<svg[^>]*width="640"[^>]*height="360"[^>]*viewBox="0 0 640 360"/)
  for (const id of ['sky', 'terrain', 'structures', 'trees', 'crosshair', 'hotbar', 'label']) {
    assert.ok(svg.includes(`id="${id}"`), `missing scene element: ${id}`)
  }
  assert.ok(svg.includes('>Деревня</text>'))
})

test('seed выбирает восемь различных визуальных вариантов', () => {
  const urls = Array.from({ length: 8 }, (_, seed) => createDemoSceneUrl(seed, 'Same label'))
  assert.equal(new Set(urls).size, 8)

  urls.forEach((url, seed) => {
    assert.ok(decodeScene(url).includes(`data-variant="${seed}"`))
  })
  assert.equal(createDemoSceneUrl(0, 'Same label'), createDemoSceneUrl(8, 'Same label'))
  assert.equal(createDemoSceneUrl(-1, 'Same label'), createDemoSceneUrl(7, 'Same label'))
  assert.equal(createDemoSceneUrl(3.9, 'Same label'), createDemoSceneUrl(3, 'Same label'))
  assert.equal(createDemoSceneUrl(Number.NaN, 'Same label'), createDemoSceneUrl(0, 'Same label'))
})

test('label экранируется как SVG-текст и кодируется для data URL', () => {
  const label = '<script>alert("x" & \'y\')</script> & Деревня ✅'
  const url = createDemoSceneUrl(2, label)
  const svg = decodeScene(url)

  assert.doesNotMatch(url, /[<>"']/)
  assert.ok(!svg.includes('<script>'))
  assert.ok(svg.includes(
    '&lt;script&gt;alert(&quot;x&quot; &amp; &apos;y&apos;)&lt;/script&gt; &amp; Деревня ✅',
  ))
})

test('недопустимые XML-символы и одиночные surrogate заменяются безопасно', () => {
  const svg = decodeScene(createDemoSceneUrl(0, 'A\u0000B\ud800C\udc00D'))
  assert.ok(svg.includes('>A�B�C�D</text>'))
})
