import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { cleanup, fireEvent, render, screen } from '@testing-library/react'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { useDownloadStore } from '@/lib/downloadProgress'
import type { LibraryEntry } from '@/types/library'
import { DownloadPlatformAction } from '../DownloadPlatformAction'

vi.mock('@/lib/tauri', () => ({
  listInstallLocations: vi.fn(),
  addInstallLocation: vi.fn(),
  removeInstallLocation: vi.fn(),
  enqueueSteamDownload: vi.fn(),
}))
vi.mock('@/hooks/useDownloadQueue', () => ({
  useDownloadQueue: () => ({ active: null, pending: [] }),
  queuePosition: () => null,
}))

import { enqueueSteamDownload, listInstallLocations } from '@/lib/tauri'

function baseEntry(patch: Partial<LibraryEntry> = {}): LibraryEntry {
  return {
    id: 'steam:620',
    steamAppId: '620',
    owned: true,
    hasMacBuild: true,
    preferredInstallationId: null,
    installations: [
      {
        id: '620:macos:mac',
        gameId: 'mac',
        platform: 'macos',
        path: null,
        available: true,
        launchType: 'steam',
      },
    ],
    game: {
      id: 'mac',
      title: 'Portal 2',
      sortTitle: 'portal 2',
      provider: 'steam',
      platform: 'macos',
      launchConfig: { type: 'steam', appId: '620' },
      artwork: {},
      favorite: false,
      hidden: false,
      dateAdded: '2026-01-01T00:00:00Z',
      totalPlaytimeSeconds: 0,
      achievements: [],
    },
    ...patch,
  }
}

beforeEach(() => {
  vi.mocked(listInstallLocations).mockResolvedValue([
    {
      id: 'this-mac',
      label: 'This Mac',
      path: null,
      available: true,
      freeBytes: 80_000_000_000,
      totalBytes: 500_000_000_000,
      isDefault: true,
      gameCount: 0,
    },
  ])
  vi.mocked(enqueueSteamDownload).mockResolvedValue(undefined)
})

afterEach(() => {
  cleanup()
  vi.clearAllMocks()
  useDownloadStore.setState({ tasks: {}, failures: {}, platforms: {} })
})

it('offers downloading the Windows version when only macOS is installed', async () => {
  render(
    <QueryClientProvider
      client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}
    >
      <DownloadPlatformAction entry={baseEntry()} signedIn macSteamInstalled order={3} />
    </QueryClientProvider>,
  )
  fireEvent.click(screen.getByRole('button', { name: /Download Windows version/ }))
  await screen.findByRole('radio', { name: /This Mac/ })
  fireEvent.click(screen.getByRole('button', { name: 'Install' }))
  expect(enqueueSteamDownload).toHaveBeenCalledWith('620', 'this-mac', 'windows', false)
})

it('offers downloading the macOS version when only Windows is installed on a dual-platform game', () => {
  render(
    <QueryClientProvider
      client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}
    >
      <DownloadPlatformAction
        entry={baseEntry({
          installations: [
            {
              id: '620:windows:/Games/portal2.exe',
              gameId: 'win',
              platform: 'windows',
              path: '/Games/portal2.exe',
              available: true,
              launchType: 'wine',
            },
          ],
        })}
        signedIn
        macSteamInstalled
        order={3}
      />
    </QueryClientProvider>,
  )
  fireEvent.click(screen.getByRole('button', { name: /Download macOS version/ }))
  fireEvent.click(screen.getByRole('button', { name: 'Install' }))
  expect(enqueueSteamDownload).toHaveBeenCalledWith('620', undefined, 'macos', false)
})

it('renders nothing once both platforms are installed', () => {
  const { container } = render(
    <QueryClientProvider client={new QueryClient()}>
      <DownloadPlatformAction
        entry={baseEntry({
          installations: [
            {
              id: '620:macos:mac',
              gameId: 'mac',
              platform: 'macos',
              path: null,
              available: true,
              launchType: 'steam',
            },
            {
              id: '620:windows:/Games/portal2.exe',
              gameId: 'win',
              platform: 'windows',
              path: '/Games/portal2.exe',
              available: true,
              launchType: 'wine',
            },
          ],
        })}
        signedIn
        macSteamInstalled
        order={3}
      />
    </QueryClientProvider>,
  )
  expect(container).toBeEmptyDOMElement()
})
