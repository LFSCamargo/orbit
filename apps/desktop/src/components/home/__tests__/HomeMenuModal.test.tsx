import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { DEFAULT_APP_PREFERENCES } from '@/lib/appPreferences'
import { getAppIcons, openXboxCloud } from '@/lib/tauri'
import { usePreferencesStore } from '@/stores/preferences.store'
import { useUiStore } from '@/stores/ui.store'
import { useXcloudPlayerStore } from '@/stores/xcloudPlayer.store'
import { HomeMenuModal } from '../HomeMenuModal'

vi.mock('@/lib/tauri', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@/lib/tauri')>()),
  openXboxCloud: vi.fn(),
  getAppIcons: vi.fn(),
}))

function renderMenu() {
  return render(
    <QueryClientProvider client={new QueryClient()}>
      <HomeMenuModal family="xbox" />
    </QueryClientProvider>,
  )
}

beforeEach(() => {
  vi.mocked(openXboxCloud).mockReset().mockResolvedValue(undefined)
  vi.mocked(getAppIcons)
    .mockReset()
    .mockResolvedValue({ devMode: false, selected: 'classic', icons: [] })
  useUiStore.setState({ homeMenuOpen: true })
})

afterEach(cleanup)

it('offers Xbox Cloud Gaming once it was opened from Settings', () => {
  usePreferencesStore.setState({
    ready: true,
    preferences: {
      ...DEFAULT_APP_PREFERENCES,
      onboardingCompleted: true,
      xboxCloudConnected: true,
    },
  })
  renderMenu()
  expect(screen.getByRole('button', { name: /Xbox Cloud Gaming/ })).toBeInTheDocument()
  expect(openXboxCloud).not.toHaveBeenCalled()
})

it('leaves it out until then', () => {
  usePreferencesStore.setState({
    ready: true,
    preferences: { ...DEFAULT_APP_PREFERENCES, onboardingCompleted: true },
  })
  renderMenu()
  expect(
    screen.queryByRole('button', { name: /Xbox Cloud Gaming/ }),
  ).not.toBeInTheDocument()
})

it('renders the current Orbit app icon in the menu header', () => {
  const { container } = renderMenu()
  const brandImg = container.querySelector('.session-brand img')
  expect(brandImg).toHaveAttribute('src', expect.stringContaining('app-icon'))
  expect(brandImg?.getAttribute('src')).not.toContain('orbit.svg')
})

it('shows the app icon chosen in Settings in the menu header', async () => {
  vi.mocked(getAppIcons).mockResolvedValue({
    devMode: false,
    selected: 'crimson',
    icons: [{ id: 'crimson', name: 'Crimson' }],
  })
  const { container } = renderMenu()
  await waitFor(() =>
    expect(container.querySelector('.session-brand img')?.getAttribute('src')).toContain(
      'app-icons/production/crimson',
    ),
  )
})

describe('during a cloud game', () => {
  beforeEach(() => {
    usePreferencesStore.setState({
      ready: true,
      preferences: { ...DEFAULT_APP_PREFERENCES, onboardingCompleted: true },
    })
    useXcloudPlayerStore.setState({
      stream: { productId: '9NVQBQ3F6W9W', title: 'Call of Duty' },
      paused: true,
    })
  })
  afterEach(() => useXcloudPlayerStore.setState({ stream: null, paused: false }))

  it('offers Continue, Stop game and Back to Orbit for the paused stream', () => {
    renderMenu()
    expect(screen.getByRole('heading', { name: 'Call of Duty' })).toBeInTheDocument()
    expect(screen.getByRole('button', { name: /^Continue/ })).toBeInTheDocument()
    expect(screen.getByRole('button', { name: /^Stop game/ })).toBeInTheDocument()
    expect(screen.getByRole('button', { name: /^Back to Orbit/ })).toBeInTheDocument()
  })

  it('Continue goes back into the stream', () => {
    renderMenu()
    fireEvent.click(screen.getByRole('button', { name: /^Continue/ }))
    expect(useXcloudPlayerStore.getState()).toMatchObject({ paused: false })
    expect(useXcloudPlayerStore.getState().stream).not.toBeNull()
    expect(useUiStore.getState().homeMenuOpen).toBe(false)
  })

  it('Stop game ends the stream', () => {
    renderMenu()
    fireEvent.click(screen.getByRole('button', { name: /^Stop game/ }))
    expect(useXcloudPlayerStore.getState().stream).toBeNull()
    expect(useUiStore.getState().homeMenuOpen).toBe(false)
  })

  it('Back to Orbit keeps the stream paused in the background', () => {
    renderMenu()
    fireEvent.click(screen.getByRole('button', { name: /^Back to Orbit/ }))
    expect(useXcloudPlayerStore.getState()).toMatchObject({ paused: true })
    expect(useXcloudPlayerStore.getState().stream).not.toBeNull()
    expect(useUiStore.getState().homeMenuOpen).toBe(false)
  })
})
