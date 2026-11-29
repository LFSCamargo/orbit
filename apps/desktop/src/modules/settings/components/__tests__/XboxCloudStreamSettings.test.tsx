import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { getCloudStreamSettings, setCloudStreamSettings } from '@/lib/tauri'
import { smoothingSupported } from '@/modules/xcloud-player/smoothing'
import { DEFAULT_CLOUD_STREAM_SETTINGS, type CloudStreamSettings } from '@/types/xcloud'
import { XboxCloudStreamSettings } from '../XboxCloudStreamSettings'

vi.mock('@/lib/tauri', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@/lib/tauri')>()),
  getCloudStreamSettings: vi.fn(),
  setCloudStreamSettings: vi.fn(),
}))
vi.mock('@/modules/xcloud-player/smoothing', () => ({ smoothingSupported: vi.fn() }))

function renderPanel() {
  return render(
    <QueryClientProvider client={new QueryClient()}>
      <XboxCloudStreamSettings />
    </QueryClientProvider>,
  )
}

beforeEach(() => {
  vi.mocked(getCloudStreamSettings)
    .mockReset()
    .mockResolvedValue(DEFAULT_CLOUD_STREAM_SETTINGS)
  vi.mocked(setCloudStreamSettings)
    .mockReset()
    .mockImplementation(async (settings: CloudStreamSettings) => settings)
  vi.mocked(smoothingSupported).mockReturnValue(true)
})

afterEach(cleanup)

it('shows the saved settings: overlay off, priority, display and rumble on', async () => {
  renderPanel()
  expect(
    await screen.findByRole('switch', { name: 'Diagnostics overlay' }),
  ).toHaveAttribute('aria-checked', 'false')
  for (const name of [
    'Prioritize the stream',
    'Keep the display awake',
    'Controller rumble',
  ]) {
    expect(screen.getByRole('switch', { name })).toHaveAttribute('aria-checked', 'true')
  }
  expect(screen.getByRole('combobox', { name: 'Smoothing' })).toHaveValue('lowLatency')
  expect(screen.getByRole('combobox', { name: 'Picture' })).toHaveValue('fit')
})

it('turns the diagnostics overlay on and keeps every other setting', async () => {
  renderPanel()
  fireEvent.click(await screen.findByRole('switch', { name: 'Diagnostics overlay' }))
  await waitFor(() =>
    expect(setCloudStreamSettings).toHaveBeenCalledWith({
      ...DEFAULT_CLOUD_STREAM_SETTINGS,
      showDiagnostics: true,
    }),
  )
  await waitFor(() =>
    expect(screen.getByRole('switch', { name: 'Diagnostics overlay' })).toHaveAttribute(
      'aria-checked',
      'true',
    ),
  )
})

it('saves smoothing and picture choices', async () => {
  renderPanel()
  fireEvent.change(await screen.findByRole('combobox', { name: 'Smoothing' }), {
    target: { value: 'smooth' },
  })
  await waitFor(() =>
    expect(setCloudStreamSettings).toHaveBeenLastCalledWith(
      expect.objectContaining({ smoothing: 'smooth' }),
    ),
  )
  fireEvent.change(screen.getByRole('combobox', { name: 'Picture' }), {
    target: { value: 'fill' },
  })
  await waitFor(() =>
    expect(setCloudStreamSettings).toHaveBeenLastCalledWith(
      expect.objectContaining({ smoothing: 'smooth', videoFit: 'fill' }),
    ),
  )
})

it('explains and disables smoothing when the WebView cannot buffer', async () => {
  vi.mocked(smoothingSupported).mockReturnValue(false)
  renderPanel()
  expect(await screen.findByRole('combobox', { name: 'Smoothing' })).toBeDisabled()
  expect(screen.getByText(/smoothing is unavailable/)).toBeTruthy()
})

it('says why a change was not saved', async () => {
  vi.mocked(setCloudStreamSettings).mockRejectedValue('Settings are read-only')
  renderPanel()
  fireEvent.click(await screen.findByRole('switch', { name: 'Controller rumble' }))
  expect(await screen.findByRole('alert')).toHaveTextContent('Settings are read-only')
})
