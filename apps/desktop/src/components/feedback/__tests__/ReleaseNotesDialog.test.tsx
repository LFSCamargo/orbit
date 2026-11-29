import { fireEvent, render, screen } from '@testing-library/react'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { openExternalUrl } from '@/lib/tauri'
import { ReleaseNotesDialog } from '../ReleaseNotesDialog'

vi.mock('@/lib/tauri', () => ({
  openExternalUrl: vi.fn().mockResolvedValue(undefined),
}))

const baseProps = {
  id: 'app-update',
  open: true,
  eyebrow: 'Update',
  title: 'Orbit 2.0',
  fromVersion: '1.0.0',
  toVersion: '2.0.0',
  details: '50 MB',
  notes: 'Bug fixes',
  footnote: 'Restarts Orbit.',
  primaryLabel: 'Update',
  primaryIcon: <span>icon</span>,
  secondaryLabel: 'Later',
  onPrimary: vi.fn(),
  onSecondary: vi.fn(),
  onDismiss: vi.fn(),
}

describe('ReleaseNotesDialog external URLs', () => {
  beforeEach(() => {
    vi.mocked(openExternalUrl).mockClear()
  })

  it('rejects javascript: and non-https release URLs', () => {
    const { rerender } = render(
      <ReleaseNotesDialog {...baseProps} releaseUrl="javascript:alert(1)" />,
    )
    expect(screen.queryByRole('link', { name: /Release page/i })).not.toBeInTheDocument()

    rerender(
      <ReleaseNotesDialog {...baseProps} releaseUrl="http://example.com/release" />,
    )
    expect(screen.queryByRole('link', { name: /Release page/i })).not.toBeInTheDocument()
  })

  it('opens valid https release URLs via openExternalUrl without navigating webview', () => {
    render(
      <ReleaseNotesDialog
        {...baseProps}
        releaseUrl="https://github.com/orbit/orbit/releases/tag/v2.0.0"
      />,
    )
    const link = screen.getByRole('link', { name: /Release page/i })
    expect(link).toHaveAttribute(
      'href',
      'https://github.com/orbit/orbit/releases/tag/v2.0.0',
    )
    expect(link).toHaveAttribute('target', '_blank')
    expect(link).toHaveAttribute('rel', 'noreferrer')

    const event = new MouseEvent('click', { bubbles: true, cancelable: true })
    fireEvent(link, event)
    expect(event.defaultPrevented).toBe(true)
    expect(openExternalUrl).toHaveBeenCalledWith(
      'https://github.com/orbit/orbit/releases/tag/v2.0.0',
    )
  })
})
