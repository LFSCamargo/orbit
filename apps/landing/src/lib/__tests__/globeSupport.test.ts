import { afterEach, expect, it, vi } from 'vitest'
import { canShow3DGlobe, isSoftwareRenderer, readGlobeSupport } from '../globeSupport'

afterEach(() => {
  vi.restoreAllMocks()
})

it('shows the 3D globe only with WebGL, motion and a wide enough window', () => {
  const ok = { webgl: true, reducedMotion: false, width: 1440 }
  expect(canShow3DGlobe(ok)).toBe(true)
  expect(canShow3DGlobe({ ...ok, webgl: false })).toBe(false)
  expect(canShow3DGlobe({ ...ok, reducedMotion: true })).toBe(false)
  expect(canShow3DGlobe({ ...ok, width: 390 })).toBe(false)
})

it('treats software rendering as no GPU', () => {
  for (const name of [
    'Google SwiftShader',
    'llvmpipe (LLVM 15)',
    'Microsoft Basic Render Driver',
  ])
    expect(isSoftwareRenderer(name)).toBe(true)
  expect(isSoftwareRenderer('ANGLE (Apple, ANGLE Metal Renderer: Apple M3 Pro)')).toBe(
    false,
  )
})

it('releases the probed WebGL context via WEBGL_lose_context', () => {
  const loseContext = vi.fn()
  const gl = {
    getExtension: vi.fn((name: string) => {
      if (name === 'WEBGL_debug_renderer_info') return { UNMASKED_RENDERER_WEBGL: 1 }
      if (name === 'WEBGL_lose_context') return { loseContext }
      return null
    }),
    getParameter: vi.fn(() => 'Apple M3 Pro'),
  }
  const canvas = {
    getContext: vi.fn((kind: string) => (kind === 'webgl2' ? gl : null)),
  }
  const createElement = document.createElement.bind(document)
  vi.spyOn(document, 'createElement').mockImplementation(((tag: string) =>
    tag === 'canvas'
      ? (canvas as unknown as HTMLCanvasElement)
      : createElement(tag)) as typeof document.createElement)

  const support = readGlobeSupport()

  expect(support.webgl).toBe(true)
  expect(loseContext).toHaveBeenCalledTimes(1)
})
