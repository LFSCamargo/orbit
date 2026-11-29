import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { cleanup, renderHook, waitFor } from '@testing-library/react'
import type { ReactNode } from 'react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { getLibraryEntry } from '@/lib/tauri'
import { useUiStore } from '@/stores/ui.store'
import type { LibraryEntry } from '@/types/library'
import { useHomeHero } from '../useHomeHero'

vi.mock('@/lib/tauri', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@/lib/tauri')>()),
  getLibraryEntry: vi.fn(),
}))

function makeEntry(id: string, title: string): LibraryEntry {
  return {
    id,
    steamAppId: null,
    game: {
      id,
      title,
      sortTitle: title.toLowerCase(),
      provider: 'native',
      platform: 'macos',
      launchConfig: { type: 'open-file', filePath: `/Applications/${title}.app` },
      artwork: {},
      favorite: false,
      hidden: false,
      dateAdded: '2026-01-01T00:00:00Z',
      totalPlaytimeSeconds: 0,
      achievements: [],
    },
    installations: [],
    owned: true,
    preferredInstallationId: null,
  }
}

describe('useHomeHero IPC gating', () => {
  beforeEach(() => {
    vi.mocked(getLibraryEntry).mockReset().mockResolvedValue(null)
    useUiStore.setState({ heroGameId: null })
  })

  afterEach(cleanup)

  it('skips getLibraryEntry when heroGameId is already in entries', () => {
    const entry = makeEntry('local-1', 'Hades')
    useUiStore.setState({ heroGameId: 'local-1' })
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } })
    const wrapper = ({ children }: { children: ReactNode }) => (
      <QueryClientProvider client={client}>{children}</QueryClientProvider>
    )

    const { result } = renderHook(() => useHomeHero([entry]), { wrapper })
    expect(result.current?.id).toBe('local-1')
    expect(getLibraryEntry).not.toHaveBeenCalled()
  })

  it('fetches getLibraryEntry when heroGameId is absent from entries and extra', async () => {
    const entry = makeEntry('local-1', 'Hades')
    const remote = makeEntry('remote-2', 'Celeste')
    vi.mocked(getLibraryEntry).mockResolvedValue(remote)
    useUiStore.setState({ heroGameId: 'remote-2' })
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } })
    const wrapper = ({ children }: { children: ReactNode }) => (
      <QueryClientProvider client={client}>{children}</QueryClientProvider>
    )

    const { result } = renderHook(() => useHomeHero([entry]), { wrapper })
    await waitFor(() => expect(result.current?.id).toBe('remote-2'))
    expect(getLibraryEntry).toHaveBeenCalledWith('remote-2')
  })
})
