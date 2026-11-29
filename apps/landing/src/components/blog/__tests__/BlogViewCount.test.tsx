import { act, render, screen } from '@testing-library/react'
import { afterEach, describe, expect, it, vi } from 'vitest'

afterEach(() => {
  vi.unstubAllGlobals()
  vi.useRealTimers()
  vi.resetModules()
})

describe('BlogViewCount', () => {
  it('clears the cached request on failure so a subsequent mount retries', async () => {
    const fetchMock = vi
      .fn()
      .mockResolvedValueOnce({ ok: false, status: 503 })
      .mockResolvedValueOnce({ ok: true, json: async () => ({ 'post-a': 42 }) })
    vi.stubGlobal('fetch', fetchMock)

    const { BlogViewCount } = await import('../BlogViewCount')

    const first = render(<BlogViewCount slug="post-a" />)
    await act(async () => {
      await Promise.resolve()
    })
    expect(first.container.textContent).toContain('—')
    first.unmount()

    render(<BlogViewCount slug="post-a" />)
    await act(async () => {
      await Promise.resolve()
    })
    expect(screen.getByText(/42/)).toBeInTheDocument()
    expect(fetchMock).toHaveBeenCalledTimes(2)
  })

  it('refreshes cached counts after the TTL expires', async () => {
    vi.useFakeTimers()
    const fetchMock = vi
      .fn()
      .mockResolvedValueOnce({ ok: true, json: async () => ({ 'post-a': 10 }) })
      .mockResolvedValueOnce({ ok: true, json: async () => ({ 'post-a': 25 }) })
    vi.stubGlobal('fetch', fetchMock)

    const { BlogViewCount } = await import('../BlogViewCount')

    const first = render(<BlogViewCount slug="post-a" />)
    await act(async () => {
      await Promise.resolve()
    })
    expect(screen.getByText(/10/)).toBeInTheDocument()
    first.unmount()

    await act(async () => {
      vi.advanceTimersByTime(31_000)
    })

    render(<BlogViewCount slug="post-a" />)
    await act(async () => {
      await Promise.resolve()
    })
    expect(screen.getByText(/25/)).toBeInTheDocument()
    expect(fetchMock).toHaveBeenCalledTimes(2)
  })
})
