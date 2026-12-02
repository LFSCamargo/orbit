import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react'
import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { afterEach, expect, it, vi } from 'vitest'
import type { CompressionStatus, CompressionTarget } from '@/types/compression'
import type { DownloadQueue } from '@/types/downloads'
import { CompressGameAction } from '../CompressGameAction'

vi.mock('@/lib/tauri', () => ({
  getCompressionTarget: vi.fn(),
  getDownloadQueue: vi.fn(),
  getGameCompression: vi.fn(),
  setGameFolderCompression: vi.fn(),
}))
import {
  getCompressionTarget,
  getDownloadQueue,
  getGameCompression,
  setGameFolderCompression,
} from '@/lib/tauri'
vi.mock('@/lib/toast', () => ({ notify: { error: vi.fn(), success: vi.fn() } }))

const idleStatus: CompressionStatus = {
  enabled: false,
  running: false,
  compressing: false,
  gamesDone: 0,
  gamesTotal: 0,
  currentTitle: null,
  bytesDone: 0,
  bytesTotal: 0,
  savedBytes: 0,
  skippedGames: 0,
  error: null,
  compressedRoots: [],
}

function renderAction(
  target: CompressionTarget | null,
  options: {
    disabled?: boolean
    status?: CompressionStatus
    queue?: DownloadQueue
  } = {},
) {
  vi.mocked(getCompressionTarget).mockResolvedValue(target)
  vi.mocked(getGameCompression).mockResolvedValue(options.status ?? idleStatus)
  vi.mocked(getDownloadQueue).mockResolvedValue(
    options.queue ?? { active: null, pending: [] },
  )
  vi.mocked(setGameFolderCompression).mockResolvedValue({
    ...(options.status ?? idleStatus),
    running: true,
    compressing: !(target?.compressed ?? false),
    gamesTotal: 1,
    currentTitle: 'Resident Evil Requiem',
  })
  return render(
    <QueryClientProvider
      client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}
    >
      <CompressGameAction
        path="/Volumes/HDD/SteamLibrary/steamapps/common/RESIDENT EVIL requiem/re9.exe"
        title="Resident Evil Requiem"
        disabled={options.disabled}
        order={5}
      />
    </QueryClientProvider>,
  )
}

afterEach(() => {
  cleanup()
  vi.clearAllMocks()
})

it('confirms APFS compression for a single game and queues setGameFolderCompression', async () => {
  renderAction({
    root: '/Volumes/HDD/SteamLibrary/steamapps/common/RESIDENT EVIL requiem',
    compressed: false,
    codec: 'apfs',
    filesystemIndependent: false,
    ready: true,
    setupHint: null,
  })
  const button = await screen.findByRole('button', { name: /Compress game/i })
  expect(screen.getByText(/Shrink game files/)).toBeTruthy()
  fireEvent.click(button)
  expect(screen.getByText('Compress Resident Evil Requiem?')).toBeTruthy()
  expect(screen.getByText(/built-in AFSC/)).toBeTruthy()
  fireEvent.click(screen.getByRole('button', { name: 'Compress game' }))
  await waitFor(() =>
    expect(setGameFolderCompression).toHaveBeenCalledWith(
      '/Volumes/HDD/SteamLibrary/steamapps/common/RESIDENT EVIL requiem',
      true,
    ),
  )
})

it('hides compression when the drive is unsupported', async () => {
  renderAction(null)
  await waitFor(() => expect(getCompressionTarget).toHaveBeenCalled())
  expect(screen.queryByRole('button', { name: /compress/i })).toBeNull()
})

it('shows Queued for compressing when this folder is waiting in the queue', async () => {
  const root = '/Volumes/HDD/SteamLibrary/steamapps/common/RESIDENT EVIL requiem'
  renderAction(
    {
      root,
      compressed: false,
      codec: 'apfs',
      filesystemIndependent: false,
      ready: true,
    },
    {
      queue: {
        active: null,
        pending: [
          {
            appId: `compress:${root}`,
            title: 'Resident Evil Requiem',
            coverUrl: null,
            paused: false,
            kind: 'compress',
            targetRoot: root,
          },
        ],
      },
    },
  )
  const button = await screen.findByRole('button', { name: /Compress game/i })
  await waitFor(() => expect(button).toBeDisabled())
  expect(screen.getByText('Queued for compressing')).toBeTruthy()
})

it('shows Decompress game when the folder is already compressed', async () => {
  const root = '/Volumes/HDD/SteamLibrary/steamapps/common/RESIDENT EVIL requiem'
  renderAction(
    {
      root,
      compressed: true,
      codec: 'apfs',
      filesystemIndependent: false,
      ready: true,
    },
    { status: { ...idleStatus, compressedRoots: [root] } },
  )
  const button = await screen.findByRole('button', { name: /Decompress game/i })
  fireEvent.click(button)
  expect(screen.getByText('Decompress Resident Evil Requiem?')).toBeTruthy()
  fireEvent.click(screen.getByRole('button', { name: 'Decompress game' }))
  await waitFor(() => expect(setGameFolderCompression).toHaveBeenCalledWith(root, false))
})

it('renders nothing when the installation path is not eligible', async () => {
  renderAction(null)
  await waitFor(() => expect(getCompressionTarget).toHaveBeenCalled())
  expect(screen.queryByRole('button', { name: /Compress|Decompress/i })).toBeNull()
})
