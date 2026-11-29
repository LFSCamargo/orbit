import { cleanup, render } from '@testing-library/react'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { useFittedTitle } from '../useFittedTitle'

function Title({ text }: { text: string }) {
  const ref = useFittedTitle(text)
  return (
    <div style={{ width: 300 }}>
      <h1 ref={ref}>{text}</h1>
    </div>
  )
}

describe('useFittedTitle layout efficiency', () => {
  afterEach(() => {
    cleanup()
    vi.restoreAllMocks()
    vi.unstubAllGlobals()
  })

  it('skips document.fonts.ready when fonts are already loaded and ignores unchanged width resizes', () => {
    let resizeCallback: ResizeObserverCallback | undefined
    class FakeResizeObserver {
      constructor(cb: ResizeObserverCallback) {
        resizeCallback = cb
      }
      observe() {}
      disconnect() {}
    }
    vi.stubGlobal('ResizeObserver', FakeResizeObserver)

    const readyThen = vi.fn()
    Object.defineProperty(document, 'fonts', {
      configurable: true,
      value: {
        status: 'loaded',
        ready: { then: readyThen },
      },
    })

    const computedSpy = vi.spyOn(window, 'getComputedStyle')
    render(<Title text="Short Title" />)
    expect(readyThen).not.toHaveBeenCalled()

    const initialCalls = computedSpy.mock.calls.length
    // Firing ResizeObserver with unchanged parent clientWidth does not refit.
    if (resizeCallback) resizeCallback([], {} as ResizeObserver)
    expect(computedSpy.mock.calls.length).toBe(initialCalls)
  })
})
