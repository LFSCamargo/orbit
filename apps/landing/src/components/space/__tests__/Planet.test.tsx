import { act, render } from '@testing-library/react'
import { afterEach, expect, it, vi } from 'vitest'
import * as globeSupport from '@/lib/globeSupport'
import { Planet } from '../Planet'

vi.mock('../OrbitGlobe', () => ({
  default: ({ frameloop }: { frameloop?: string }) => (
    <div data-testid="orbit-globe" data-frameloop={frameloop ?? 'always'} />
  ),
}))

afterEach(() => {
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
  vi.useRealTimers()
})

it('draws the photo planet with its fire rim, without waiting for WebGL', () => {
  const { container } = render(<Planet />)
  const planet = container.querySelector('.planet')
  expect(planet).not.toBeNull()
  expect(planet?.querySelector('img')?.getAttribute('src')).toBe(
    '/assets/space/globe.webp',
  )
  // jsdom has no WebGL: the 3D globe is never requested.
  expect(container.querySelector('[data-testid="orbit-globe"]')).toBeNull()
  expect(container.firstElementChild).toHaveAttribute('aria-hidden', 'true')
})

it('pauses the 3D globe frameloop when offscreen via IntersectionObserver', async () => {
  vi.useFakeTimers()
  vi.spyOn(globeSupport, 'readGlobeSupport').mockReturnValue({
    webgl: true,
    reducedMotion: false,
    width: 1440,
  })

  let onIntersect: IntersectionObserverCallback | null = null
  const disconnect = vi.fn()
  const observe = vi.fn()
  class MockIntersectionObserver {
    constructor(callback: IntersectionObserverCallback) {
      onIntersect = callback
    }
    observe = observe
    disconnect = disconnect
    unobserve = vi.fn()
    takeRecords = vi.fn(() => [])
    root = null
    rootMargin = ''
    thresholds = []
  }
  vi.stubGlobal('IntersectionObserver', MockIntersectionObserver)

  const { container, unmount } = render(<Planet />)
  await act(async () => {
    vi.advanceTimersByTime(500)
  })

  const globe = container.querySelector('[data-testid="orbit-globe"]')
  expect(globe).not.toBeNull()
  expect(globe).toHaveAttribute('data-frameloop', 'always')
  expect(observe).toHaveBeenCalledTimes(1)

  act(() => {
    onIntersect?.(
      [{ isIntersecting: false } as IntersectionObserverEntry],
      {} as IntersectionObserver,
    )
  })
  expect(globe).toHaveAttribute('data-frameloop', 'never')

  act(() => {
    onIntersect?.(
      [{ isIntersecting: true } as IntersectionObserverEntry],
      {} as IntersectionObserver,
    )
  })
  expect(globe).toHaveAttribute('data-frameloop', 'always')

  unmount()
  expect(disconnect).toHaveBeenCalledTimes(1)
})
