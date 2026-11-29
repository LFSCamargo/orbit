import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { fireEvent, render, screen } from '@testing-library/react'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import {
  openExternalUrl,
  xboxDeviceCancel,
  xboxDevicePoll,
  xboxDeviceStart,
} from '@/lib/tauri'
import { XboxDeviceCodeModal } from '../XboxDeviceCodeModal'

vi.mock('@/lib/tauri', () => ({
  openExternalUrl: vi.fn().mockResolvedValue(undefined),
  xboxDeviceStart: vi.fn(),
  xboxDevicePoll: vi.fn().mockResolvedValue({ done: false }),
  xboxDeviceCancel: vi.fn().mockResolvedValue(undefined),
}))

function renderModal() {
  const client = new QueryClient({
    defaultOptions: { queries: { retry: false } },
  })
  return render(
    <QueryClientProvider client={client}>
      <XboxDeviceCodeModal open onSignedIn={vi.fn()} onClose={vi.fn()} />
    </QueryClientProvider>,
  )
}

describe('XboxDeviceCodeModal external URLs', () => {
  beforeEach(() => {
    vi.mocked(openExternalUrl).mockClear()
    vi.mocked(xboxDeviceStart).mockReset()
    vi.mocked(xboxDevicePoll).mockResolvedValue({ done: false, account: null })
    vi.mocked(xboxDeviceCancel).mockResolvedValue(undefined)
  })

  it('rejects javascript: verification URIs without rendering a dangerous anchor', async () => {
    vi.mocked(xboxDeviceStart).mockResolvedValue({
      userCode: 'ABCD-1234',
      verificationUri: 'javascript:alert(1)',
      intervalSeconds: 60,
      expiresInSeconds: 900,
    })
    renderModal()

    await screen.findByText('ABCD-1234')
    expect(document.querySelector('a[href^="javascript:"]')).toBeNull()
    expect(screen.queryByRole('link')).not.toBeInTheDocument()
    expect(screen.queryByRole('button', { name: /Open page/i })).not.toBeInTheDocument()
    expect(openExternalUrl).not.toHaveBeenCalled()
  })

  it('opens valid https verification URIs via openExternalUrl with safe link attributes', async () => {
    vi.mocked(xboxDeviceStart).mockResolvedValue({
      userCode: 'WXYZ-9876',
      verificationUri: 'https://www.microsoft.com/link',
      intervalSeconds: 60,
      expiresInSeconds: 900,
    })
    renderModal()

    await screen.findByText('WXYZ-9876')
    const link = screen.getByRole('link', { name: /microsoft\.com\/link/i })
    expect(link).toHaveAttribute('href', 'https://www.microsoft.com/link')
    expect(link).toHaveAttribute('target', '_blank')
    expect(link).toHaveAttribute('rel', 'noreferrer')

    const event = new MouseEvent('click', { bubbles: true, cancelable: true })
    fireEvent(link, event)
    expect(event.defaultPrevented).toBe(true)
    expect(openExternalUrl).toHaveBeenCalledWith('https://www.microsoft.com/link')
  })
})
