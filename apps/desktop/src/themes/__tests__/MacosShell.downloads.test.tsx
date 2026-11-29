import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { act, render } from '@testing-library/react'
import { Profiler } from 'react'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { DrawerProvider } from '@/components/layout/DrawerProvider'
import { useDownloadStore } from '@/lib/downloadProgress'
import { MacosShell } from '../MacosShell'

vi.mock('@/hooks/useLibrary', () => ({
  useLibrary: () => ({ data: { pages: [] } }),
  useLibraryEntry: () => ({ data: null }),
}))

vi.mock('@/hooks/useBackdropTransition', () => ({
  useBackdropTransition: () => ({ active: null, outgoing: null }),
}))

describe('MacosShell download subscription', () => {
  beforeEach(() => {
    useDownloadStore.setState({ tasks: {}, failures: {} })
  })

  it('does not re-render on download progress ticks once a transfer is active', () => {
    const client = new QueryClient()
    let renders = 0
    const { container } = render(
      <QueryClientProvider client={client}>
        <DrawerProvider>
          <Profiler
            id="macos-shell"
            onRender={() => {
              renders += 1
            }}
          >
            <MacosShell family="xbox">
              <div>Content</div>
            </MacosShell>
          </Profiler>
        </DrawerProvider>
      </QueryClientProvider>,
    )

    expect(container.querySelector('.steam-activity-dot')).toBeNull()

    act(() => {
      useDownloadStore.getState().start({ key: 'steam:100', label: 'Game A' })
    })
    expect(container.querySelector('.steam-activity-dot')).not.toBeNull()
    const afterStart = renders

    act(() => {
      useDownloadStore.getState().update('steam:100', {
        phase: 'Downloading',
        component: 'Game A',
        downloadedBytes: 100,
        totalBytes: 1000,
      })
      useDownloadStore.getState().update('steam:100', {
        phase: 'Downloading',
        component: 'Game A',
        downloadedBytes: 500,
        totalBytes: 1000,
      })
      useDownloadStore.getState().start({ key: 'steam:200', label: 'Game B' })
    })
    expect(renders).toBe(afterStart)
  })
})
