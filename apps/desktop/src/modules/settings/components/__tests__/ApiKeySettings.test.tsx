import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { act, cleanup, fireEvent, render, screen } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { getMetadataCacheStats, getSetting, setSetting } from '@/lib/tauri'
import { ApiKeySettings } from '../ApiKeySettings'

vi.mock('@/lib/tauri', () => ({
  getSetting: vi.fn().mockResolvedValue(''),
  setSetting: vi.fn().mockResolvedValue(undefined),
  getMetadataCacheStats: vi.fn().mockResolvedValue({ gameCount: 5, dbPath: '/tmp/db' }),
  retrySteamCatalogMetadata: vi.fn().mockResolvedValue([]),
  testMetadataApiKeys: vi.fn().mockResolvedValue({
    thegamesdbOk: true,
    steamgriddbOk: true,
    message: 'OK',
  }),
}))

function renderSettings() {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } })
  return render(
    <QueryClientProvider client={client}>
      <ApiKeySettings />
    </QueryClientProvider>,
  )
}

describe('ApiKeySettings saved-indicator timer cleanup', () => {
  beforeEach(() => {
    vi.useFakeTimers()
    vi.mocked(getSetting).mockResolvedValue('')
    vi.mocked(setSetting).mockResolvedValue(undefined)
    vi.mocked(getMetadataCacheStats).mockResolvedValue({
      gameCount: 5,
      dbPath: '/tmp/db',
    })
  })

  afterEach(() => {
    cleanup()
    vi.useRealTimers()
    vi.clearAllMocks()
  })

  it('replaces existing saved timeout on re-save and clears timers on unmount', async () => {
    const clearSpy = vi.spyOn(window, 'clearTimeout')
    const view = renderSettings()

    const saveButtons = screen.getAllByRole('button', { name: 'Save key' })
    await act(async () => {
      fireEvent.click(saveButtons[0]!)
    })
    expect(screen.getByText('Saved')).toBeInTheDocument()

    // Advance 1500ms and re-save: previous timer is cleared so badge stays past 2000ms.
    await act(async () => {
      vi.advanceTimersByTime(1500)
      fireEvent.click(saveButtons[0]!)
    })
    expect(clearSpy).toHaveBeenCalled()

    await act(async () => {
      vi.advanceTimersByTime(1000)
    })
    expect(screen.getByText('Saved')).toBeInTheDocument()

    const clearsBeforeUnmount = clearSpy.mock.calls.length
    view.unmount()
    expect(clearSpy.mock.calls.length).toBeGreaterThan(clearsBeforeUnmount)
  })
})
