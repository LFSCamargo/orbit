import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { act, render, screen } from '@testing-library/react'
import { Profiler } from 'react'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { useDownloadStore } from '@/lib/downloadProgress'
import type { Game } from '@/types/game'
import type { LibraryEntry } from '@/types/library'
import { DetailsPrimaryAction } from '../DetailsPrimaryAction'

vi.mock('@/hooks/useDownloadQueue', () => ({
  useDownloadQueue: () => ({ active: null, pending: [] }),
  queuePosition: () => null,
}))

vi.mock('@/hooks/useGames', () => ({
  useGameActions: () => ({
    launch: { isPending: false, mutate: vi.fn() },
    playEntry: { isPending: false, mutate: vi.fn() },
    stop: { isPending: false, mutate: vi.fn() },
    update: { mutateAsync: vi.fn() },
  }),
}))

const sampleGame: Game = {
  id: 'game-1',
  title: 'Hades',
  sortTitle: 'hades',
  provider: 'steam',
  platform: 'windows',
  launchConfig: { type: 'steam', appId: '1145360' },
  artwork: {},
  favorite: false,
  hidden: false,
  dateAdded: '2026-01-01T00:00:00Z',
  totalPlaytimeSeconds: 0,
  achievements: [],
}

const sampleEntry: LibraryEntry = {
  id: 'steam:1145360',
  steamAppId: '1145360',
  game: sampleGame,
  installations: [],
  owned: true,
  preferredInstallationId: null,
}

describe('DetailsPrimaryAction download subscription', () => {
  beforeEach(() => {
    useDownloadStore.setState({ tasks: {}, failures: {} })
  })

  it('does not re-render on progress updates for unrelated downloads', () => {
    const client = new QueryClient()
    let renders = 0
    render(
      <QueryClientProvider client={client}>
        <Profiler
          id="details-primary-action"
          onRender={() => {
            renders += 1
          }}
        >
          <DetailsPrimaryAction
            entry={sampleEntry}
            game={sampleGame}
            running={false}
            sessionId={null}
            signedIn
          />
        </Profiler>
      </QueryClientProvider>,
    )

    const initialRenders = renders
    act(() => {
      useDownloadStore.getState().start({ key: 'steam:999999', label: 'Other Game' })
      useDownloadStore.getState().update('steam:999999', {
        phase: 'Downloading',
        component: 'Other Game',
        downloadedBytes: 500,
        totalBytes: 1000,
      })
    })
    expect(renders).toBe(initialRenders)

    act(() => {
      useDownloadStore.getState().start({ key: 'steam:1145360', label: 'Hades' })
    })
    expect(screen.getByText('Downloading…')).toBeInTheDocument()
    const afterStart = renders

    // Subsequent progress ticks for the same active download do not re-render the button.
    act(() => {
      useDownloadStore.getState().update('steam:1145360', {
        phase: 'Downloading',
        component: 'Hades',
        downloadedBytes: 600,
        totalBytes: 1000,
      })
    })
    expect(renders).toBe(afterStart)
  })
})
