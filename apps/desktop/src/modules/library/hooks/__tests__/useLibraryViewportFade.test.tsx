import { render } from '@testing-library/react'
import { useRef } from 'react'
import { afterEach, expect, it, vi } from 'vitest'
import { useLibraryViewportFade } from '../useLibraryViewportFade'

function Grid() {
  const ref = useRef<HTMLDivElement>(null)
  useLibraryViewportFade(ref)
  return (
    <div className="library-workspace" data-testid="workspace">
      <div ref={ref} />
    </div>
  )
}

afterEach(() => vi.unstubAllGlobals())

it('recomputes the fade when sibling sections move the grid', () => {
  const observed: Element[] = []
  vi.stubGlobal(
    'ResizeObserver',
    class {
      observe(el: Element) {
        observed.push(el)
      }
      disconnect() {}
    },
  )
  const { getByTestId } = render(<Grid />)
  expect(observed).toContain(getByTestId('workspace'))
})
