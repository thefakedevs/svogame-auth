const SCENE_VARIANTS = [
  {
    skyTop: '#63b3ed', skyBottom: '#d9f2ff', sun: '#fff3a3',
    grass: '#65a30d', grassLight: '#a3e635', dirt: '#92400e', stone: '#78716c',
    wood: '#78350f', leaves: '#166534', leavesLight: '#22c55e',
    wall: '#d6b98c', roof: '#9f1239', accent: '#fbbf24', structure: 'house',
  },
  {
    skyTop: '#7c3aed', skyBottom: '#fb923c', sun: '#ffedd5',
    grass: '#ca8a04', grassLight: '#fde047', dirt: '#9a3412', stone: '#a8a29e',
    wood: '#7c2d12', leaves: '#4d7c0f', leavesLight: '#a3e635',
    wall: '#e7c98f', roof: '#7c2d12', accent: '#fb7185', structure: 'tower',
  },
  {
    skyTop: '#111827', skyBottom: '#475569', sun: '#e2e8f0',
    grass: '#94a3b8', grassLight: '#f8fafc', dirt: '#64748b', stone: '#475569',
    wood: '#454b63', leaves: '#1e4d4b', leavesLight: '#5eead4',
    wall: '#94a3b8', roof: '#312e81', accent: '#67e8f9', structure: 'fort',
  },
  {
    skyTop: '#38bdf8', skyBottom: '#fef3c7', sun: '#fef08a',
    grass: '#4d7c0f', grassLight: '#bef264', dirt: '#78350f', stone: '#857b70',
    wood: '#692f19', leaves: '#c2410c', leavesLight: '#f59e0b',
    wall: '#e8d8b5', roof: '#465f8c', accent: '#f97316', structure: 'house',
  },
  {
    skyTop: '#f43f5e', skyBottom: '#fdba74', sun: '#fff7ed',
    grass: '#a16207', grassLight: '#facc15', dirt: '#7c2d12', stone: '#9c8b7a',
    wood: '#5b2c16', leaves: '#3f6212', leavesLight: '#84cc16',
    wall: '#c99b6b', roof: '#581c87', accent: '#fde68a', structure: 'tower',
  },
  {
    skyTop: '#172554', skyBottom: '#6d28d9', sun: '#ddd6fe',
    grass: '#47656f', grassLight: '#7dd3fc', dirt: '#3f3d56', stone: '#292f45',
    wood: '#3b2545', leaves: '#6b21a8', leavesLight: '#e879f9',
    wall: '#626b8c', roof: '#181d36', accent: '#c4b5fd', structure: 'fort',
  },
  {
    skyTop: '#f9a8d4', skyBottom: '#fff1f2', sun: '#fff7ae',
    grass: '#4d7c0f', grassLight: '#a3e635', dirt: '#8b5e48', stone: '#8d8298',
    wood: '#6b3f2a', leaves: '#be185d', leavesLight: '#f9a8d4',
    wall: '#f2d7c4', roof: '#9d4edd', accent: '#ec4899', structure: 'house',
  },
  {
    skyTop: '#0f766e', skyBottom: '#bef264', sun: '#fef9c3',
    grass: '#3f6212', grassLight: '#a3e635', dirt: '#4d3b2c', stone: '#55665d',
    wood: '#3f2d20', leaves: '#14532d', leavesLight: '#4ade80',
    wall: '#8a9a72', roof: '#134e4a', accent: '#a7f3d0', structure: 'tower',
  },
] as const

type SceneVariant = typeof SCENE_VARIANTS[number]
type Random = () => number

interface Terrain {
  svg: string
  heights: number[]
}

function getVariantIndex(seed: number) {
  const integerSeed = Number.isFinite(seed) ? Math.trunc(seed) : 0
  return ((integerSeed % SCENE_VARIANTS.length) + SCENE_VARIANTS.length) % SCENE_VARIANTS.length
}

function createRandom(seed: number): Random {
  let state = seed >>> 0
  return () => {
    state = (state + 0x6d2b79f5) >>> 0
    let value = state
    value = Math.imul(value ^ (value >>> 15), value | 1)
    value ^= value + Math.imul(value ^ (value >>> 7), value | 61)
    return ((value ^ (value >>> 14)) >>> 0) / 4294967296
  }
}

function escapeSvgText(value: string) {
  let sanitized = ''
  for (let index = 0; index < value.length; index += 1) {
    const code = value.charCodeAt(index)
    if (code >= 0xd800 && code <= 0xdbff) {
      const next = value.charCodeAt(index + 1)
      if (next >= 0xdc00 && next <= 0xdfff) {
        sanitized += value[index] + value[index + 1]
        index += 1
      } else {
        sanitized += '\ufffd'
      }
      continue
    }

    const isLowSurrogate = code >= 0xdc00 && code <= 0xdfff
    const isInvalidControl = (code >= 0x00 && code <= 0x08)
      || code === 0x0b
      || code === 0x0c
      || (code >= 0x0e && code <= 0x1f)
      || code === 0xfffe
      || code === 0xffff
    sanitized += isLowSurrogate || isInvalidControl ? '\ufffd' : value[index]
  }

  return sanitized.replace(/[&<>"']/g, (character) => {
    switch (character) {
      case '&': return '&amp;'
      case '<': return '&lt;'
      case '>': return '&gt;'
      case '"': return '&quot;'
      case '\'': return '&apos;'
      default: return character
    }
  })
}

function encodeSvg(svg: string) {
  const encoded = encodeURIComponent(svg).replace(
    /[!'()*]/g,
    (character) => `%${character.charCodeAt(0).toString(16).toUpperCase()}`,
  )
  return `data:image/svg+xml,${encoded}`
}

function renderTerrain(random: Random, variant: SceneVariant): Terrain {
  const heights: number[] = []
  const blocks: string[] = []

  for (let column = 0; column < 20; column += 1) {
    const height = 3 + Math.floor(random() * 3)
    const x = column * 32
    const top = 352 - height * 32
    heights.push(height)

    for (let row = 0; row < height; row += 1) {
      const y = top + row * 32
      const fill = row === 0
        ? variant.grass
        : row === height - 1 ? variant.stone : variant.dirt
      blocks.push(
        `<rect x="${x}" y="${y}" width="32" height="32" fill="${fill}" stroke="#1f2937" stroke-opacity="0.35"/>`,
      )

      if (row === 0) {
        blocks.push(`<rect x="${x}" y="${y + 18}" width="32" height="14" fill="${variant.dirt}"/>`)
        blocks.push(`<path d="M${x} ${y + 9}h32" stroke="${variant.grassLight}" stroke-width="5"/>`)
      } else if (random() > 0.45) {
        const detailX = x + 6 + Math.floor(random() * 14)
        const detailY = y + 8 + Math.floor(random() * 14)
        blocks.push(
          `<rect x="${detailX}" y="${detailY}" width="7" height="5" fill="${variant.stone}" opacity="0.65"/>`,
        )
      }
    }
  }

  blocks.push(`<rect x="0" y="352" width="640" height="8" fill="${variant.stone}"/>`)
  return { svg: blocks.join(''), heights }
}

function renderTree(x: number, groundY: number, variant: SceneVariant) {
  return [
    `<rect x="${x - 8}" y="${groundY - 62}" width="16" height="62" fill="${variant.wood}" stroke="#1f2937" stroke-width="2"/>`,
    `<rect x="${x - 32}" y="${groundY - 92}" width="64" height="38" fill="${variant.leaves}"/>`,
    `<rect x="${x - 22}" y="${groundY - 112}" width="44" height="24" fill="${variant.leaves}"/>`,
    `<rect x="${x - 42}" y="${groundY - 76}" width="84" height="22" fill="${variant.leaves}"/>`,
    `<rect x="${x - 22}" y="${groundY - 106}" width="20" height="12" fill="${variant.leavesLight}"/>`,
    `<rect x="${x + 12}" y="${groundY - 86}" width="20" height="12" fill="${variant.leavesLight}"/>`,
  ].join('')
}

function renderStructure(x: number, groundY: number, variant: SceneVariant) {
  const stroke = 'stroke="#182230" stroke-width="3"'
  if (variant.structure === 'tower') {
    return [
      `<rect x="${x}" y="${groundY - 126}" width="80" height="126" fill="${variant.wall}" ${stroke}/>`,
      `<rect x="${x - 8}" y="${groundY - 142}" width="24" height="24" fill="${variant.roof}" ${stroke}/>`,
      `<rect x="${x + 28}" y="${groundY - 142}" width="24" height="24" fill="${variant.roof}" ${stroke}/>`,
      `<rect x="${x + 64}" y="${groundY - 142}" width="24" height="24" fill="${variant.roof}" ${stroke}/>`,
      `<rect x="${x + 30}" y="${groundY - 42}" width="22" height="42" fill="${variant.wood}" ${stroke}/>`,
      `<rect x="${x + 12}" y="${groundY - 102}" width="18" height="24" fill="${variant.accent}" ${stroke}/>`,
      `<rect x="${x + 52}" y="${groundY - 102}" width="18" height="24" fill="${variant.accent}" ${stroke}/>`,
    ].join('')
  }

  if (variant.structure === 'fort') {
    return [
      `<rect x="${x}" y="${groundY - 62}" width="160" height="62" fill="${variant.wall}" ${stroke}/>`,
      `<rect x="${x - 12}" y="${groundY - 102}" width="38" height="102" fill="${variant.wall}" ${stroke}/>`,
      `<rect x="${x + 134}" y="${groundY - 102}" width="38" height="102" fill="${variant.wall}" ${stroke}/>`,
      `<rect x="${x - 12}" y="${groundY - 114}" width="14" height="16" fill="${variant.roof}"/>`,
      `<rect x="${x + 12}" y="${groundY - 114}" width="14" height="16" fill="${variant.roof}"/>`,
      `<rect x="${x + 134}" y="${groundY - 114}" width="14" height="16" fill="${variant.roof}"/>`,
      `<rect x="${x + 158}" y="${groundY - 114}" width="14" height="16" fill="${variant.roof}"/>`,
      `<rect x="${x + 66}" y="${groundY - 42}" width="28" height="42" fill="${variant.wood}" ${stroke}/>`,
      `<rect x="${x + 20}" y="${groundY - 48}" width="24" height="18" fill="${variant.accent}" ${stroke}/>`,
      `<rect x="${x + 116}" y="${groundY - 48}" width="24" height="18" fill="${variant.accent}" ${stroke}/>`,
    ].join('')
  }

  return [
    `<rect x="${x}" y="${groundY - 72}" width="128" height="72" fill="${variant.wall}" ${stroke}/>`,
    `<rect x="${x - 10}" y="${groundY - 82}" width="148" height="16" fill="${variant.roof}" ${stroke}/>`,
    `<rect x="${x + 8}" y="${groundY - 98}" width="112" height="16" fill="${variant.roof}" ${stroke}/>`,
    `<rect x="${x + 26}" y="${groundY - 114}" width="76" height="16" fill="${variant.roof}" ${stroke}/>`,
    `<rect x="${x + 52}" y="${groundY - 42}" width="26" height="42" fill="${variant.wood}" ${stroke}/>`,
    `<rect x="${x + 14}" y="${groundY - 56}" width="24" height="22" fill="${variant.accent}" ${stroke}/>`,
    `<rect x="${x + 90}" y="${groundY - 56}" width="24" height="22" fill="${variant.accent}" ${stroke}/>`,
  ].join('')
}

function renderHotbar(variant: SceneVariant, selected: number) {
  const slots: string[] = []
  for (let index = 0; index < 9; index += 1) {
    const x = 88 + index * 52
    const isSelected = index === selected
    slots.push(
      `<rect x="${x}" y="306" width="48" height="42" rx="3" fill="#111827" fill-opacity="0.86" stroke="${isSelected ? variant.accent : '#d1d5db'}" stroke-width="${isSelected ? 3 : 2}"/>`,
    )

    if ((index + selected) % 3 === 0) {
      slots.push(`<rect x="${x + 11}" y="315" width="26" height="24" fill="${variant.accent}" stroke="#1f2937" stroke-width="2"/>`)
      slots.push(`<path d="M${x + 11} 323h26M${x + 24} 315v24" stroke="#fff" stroke-opacity="0.45"/>`)
    } else if ((index + selected) % 3 === 1) {
      slots.push(`<path d="M${x + 13} 338L${x + 34} 313" stroke="#e5e7eb" stroke-width="5"/>`)
      slots.push(`<path d="M${x + 11} 334l8 8M${x + 10} 340l6-6" stroke="${variant.wood}" stroke-width="4"/>`)
    } else {
      slots.push(`<rect x="${x + 12}" y="316" width="24" height="22" fill="${variant.leaves}" stroke="#1f2937" stroke-width="2"/>`)
      slots.push(`<rect x="${x + 16}" y="312" width="16" height="8" fill="${variant.leavesLight}"/>`)
    }
  }

  return `<g id="hotbar"><rect x="76" y="300" width="488" height="54" rx="6" fill="#030712" fill-opacity="0.72"/>${slots.join('')}</g>`
}

export function createDemoSceneUrl(seed: number, label: string): string {
  const variantIndex = getVariantIndex(seed)
  const variant = SCENE_VARIANTS[variantIndex]
  const terrain = renderTerrain(createRandom(variantIndex + 1), variant)
  const groundAt = (column: number) => 352 - (terrain.heights[column] ?? 3) * 32
  const firstTreeX = (2 + variantIndex % 3) * 32 + 16
  const secondTreeX = (16 - variantIndex % 2) * 32 + 16
  const structureX = 376 + (variantIndex % 2) * 32
  const structureGround = Math.min(groundAt(9), groundAt(10), groundAt(11), groundAt(12))
  const cloudShift = variantIndex * 53 % 180
  const labelWidth = Math.min(600, Math.max(140, Array.from(label).length * 9 + 28))
  const sunX = 500 - (variantIndex % 4) * 36
  const sunY = 48 + (variantIndex % 3) * 16

  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="640" height="360" viewBox="0 0 640 360" role="img" aria-labelledby="scene-title scene-description" data-variant="${variantIndex}">
<title id="scene-title">Demo scene ${variantIndex + 1}</title>
<desc id="scene-description">Deterministic block game scene with terrain, trees, a structure and game interface</desc>
<defs><linearGradient id="sky-gradient" x1="0%" y1="0%" x2="0%" y2="100%"><stop offset="0%" stop-color="${variant.skyTop}"/><stop offset="100%" stop-color="${variant.skyBottom}"/></linearGradient></defs>
<g id="sky"><rect width="640" height="360" fill="url(#sky-gradient)"/><rect x="${sunX}" y="${sunY}" width="44" height="44" fill="${variant.sun}"/><rect x="${sunX + 8}" y="${sunY + 8}" width="18" height="18" fill="#fff" opacity="0.35"/></g>
<g id="clouds" fill="#fff" opacity="0.72"><g transform="translate(${40 + cloudShift} 72)"><rect x="0" y="12" width="96" height="20"/><rect x="20" y="0" width="48" height="16"/><rect x="64" y="4" width="40" height="16"/></g><g transform="translate(${400 - Math.floor(cloudShift / 2)} 42)"><rect x="0" y="12" width="120" height="22"/><rect x="26" y="0" width="54" height="16"/><rect x="80" y="5" width="30" height="14"/></g></g>
<g id="terrain">${terrain.svg}</g>
<g id="trees">${renderTree(firstTreeX, groundAt(2 + variantIndex % 3), variant)}${renderTree(secondTreeX, groundAt(16 - variantIndex % 2), variant)}</g>
<g id="structures">${renderStructure(structureX, structureGround, variant)}</g>
<g id="crosshair" fill="none"><path d="M320 158v16M320 186v16M298 180h16M326 180h16" stroke="#111827" stroke-width="5"/><path d="M320 158v16M320 186v16M298 180h16M326 180h16" stroke="#fff" stroke-width="2"/><rect x="318" y="178" width="4" height="4" fill="#fff" stroke="none"/></g>
${renderHotbar(variant, variantIndex % 9)}
<g id="label"><rect x="12" y="12" width="${labelWidth}" height="36" rx="4" fill="#111827" opacity="0.72"/><text x="24" y="36" fill="#fff" font-family="monospace" font-size="16" font-weight="700">${escapeSvgText(label)}</text></g>
</svg>`

  return encodeSvg(svg)
}
