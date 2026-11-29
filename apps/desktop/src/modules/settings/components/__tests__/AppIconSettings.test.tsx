import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { getAppIcons, setAppIcon } from '@/lib/tauri'
import type { AppIconState } from '@/types/appIcon'
import { AppIconSettings } from '../AppIconSettings'

vi.mock('@/lib/tauri', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@/lib/tauri')>()),
  getAppIcons: vi.fn(),
  setAppIcon: vi.fn(),
}))

const PRODUCTION: AppIconState = {
  devMode: false,
  selected: 'classic',
  icons: [
    { id: 'classic', name: 'Classic' },
    { id: 'crimson', name: 'Crimson' },
    { id: 'pixel', name: 'Pixel' },
  ],
}

function renderPicker() {
  return render(
    <QueryClientProvider client={new QueryClient()}>
      <AppIconSettings />
    </QueryClientProvider>,
  )
}

beforeEach(() => {
  vi.mocked(getAppIcons).mockReset().mockResolvedValue(PRODUCTION)
  vi.mocked(setAppIcon).mockReset()
})

afterEach(cleanup)

it('lists the icons this build offers and marks the chosen one', async () => {
  renderPicker()
  const classic = await screen.findByRole('radio', { name: 'Classic' })
  expect(classic).toHaveAttribute('aria-checked', 'true')
  expect(screen.getByRole('radio', { name: 'Crimson' })).toHaveAttribute(
    'aria-checked',
    'false',
  )
  expect(screen.getAllByRole('radio')).toHaveLength(3)
})

it('saves a new icon and moves the selection to it', async () => {
  vi.mocked(setAppIcon).mockResolvedValue({ ...PRODUCTION, selected: 'crimson' })
  renderPicker()
  fireEvent.click(await screen.findByRole('radio', { name: 'Crimson' }))
  expect(setAppIcon).toHaveBeenCalledWith('crimson')
  await waitFor(() =>
    expect(screen.getByRole('radio', { name: 'Crimson' })).toHaveAttribute(
      'aria-checked',
      'true',
    ),
  )
  expect(screen.getByRole('radio', { name: 'Classic' })).toHaveAttribute(
    'aria-checked',
    'false',
  )
})

it('keeps the old selection and says why when saving fails', async () => {
  vi.mocked(setAppIcon).mockRejectedValue('Orbit has no app icon called pixel')
  renderPicker()
  fireEvent.click(await screen.findByRole('radio', { name: 'Pixel' }))
  expect(await screen.findByRole('alert')).toHaveTextContent('no app icon called pixel')
  expect(screen.getByRole('radio', { name: 'Classic' })).toHaveAttribute(
    'aria-checked',
    'true',
  )
})

it('shows the DEV MODE pack in dev builds', async () => {
  vi.mocked(getAppIcons).mockResolvedValue({
    devMode: true,
    selected: 'classic',
    icons: [
      { id: 'classic', name: 'Classic' },
      { id: 'prism', name: 'Prism' },
    ],
  })
  renderPicker()
  const classic = await screen.findByRole('radio', { name: 'Classic' })
  expect(classic).toHaveAttribute('aria-checked', 'true')
  expect(classic.querySelector('img')?.getAttribute('src')).toContain(
    'app-icons/dev/classic',
  )
  const prism = screen.getByRole('radio', { name: 'Prism' })
  expect(prism.querySelector('img')?.getAttribute('src')).toContain('app-icons/dev/prism')
  expect(screen.getByText(/dev build/i)).toBeInTheDocument()
})
