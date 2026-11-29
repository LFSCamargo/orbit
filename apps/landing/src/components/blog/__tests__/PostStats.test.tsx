import { act, fireEvent, render, screen } from '@testing-library/react'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { PostReactions, PostStatsProvider, PostViewCount } from '../PostStats'

afterEach(() => {
  vi.unstubAllGlobals()
  vi.restoreAllMocks()
})

function deferred<T>() {
  let resolve!: (value: T) => void
  let reject!: (reason?: unknown) => void
  const promise = new Promise<T>((res, rej) => {
    resolve = res
    reject = rej
  })
  return { promise, resolve, reject }
}

const initialPayload = {
  stats: { views: 5, reactions: { like: 1, love: 0, rocket: 0, game: 0 } },
  mine: [],
}

describe('PostStatsProvider', () => {
  it('rolls back optimistic reaction updates when the request fails', async () => {
    const fetchMock = vi
      .fn()
      .mockResolvedValueOnce({ ok: true, json: async () => initialPayload })
      .mockResolvedValueOnce({ ok: false, status: 503 })
    vi.stubGlobal('fetch', fetchMock)

    render(
      <PostStatsProvider slug="demo-post">
        <PostViewCount />
        <PostReactions />
      </PostStatsProvider>,
    )

    await act(async () => {
      await Promise.resolve()
    })

    const likeButton = screen.getByRole('button', { name: /^Like/ })
    expect(likeButton).toHaveAttribute('aria-pressed', 'false')
    expect(likeButton).toHaveTextContent('1')

    await act(async () => {
      fireEvent.click(likeButton)
      await Promise.resolve()
    })

    // Rolled back to confirmed server state after 503 failure.
    expect(likeButton).toHaveAttribute('aria-pressed', 'false')
    expect(likeButton).toHaveTextContent('1')
  })

  it('ignores out-of-order responses from earlier concurrent toggles', async () => {
    const firstToggle = deferred<{ ok: boolean; json: () => Promise<unknown> }>()
    const secondToggle = deferred<{ ok: boolean; json: () => Promise<unknown> }>()

    const fetchMock = vi
      .fn()
      .mockResolvedValueOnce({ ok: true, json: async () => initialPayload })
      .mockReturnValueOnce(firstToggle.promise)
      .mockReturnValueOnce(secondToggle.promise)
    vi.stubGlobal('fetch', fetchMock)

    render(
      <PostStatsProvider slug="demo-post">
        <PostReactions />
      </PostStatsProvider>,
    )

    await act(async () => {
      await Promise.resolve()
    })

    const likeButton = screen.getByRole('button', { name: /^Like/ })
    const rocketButton = screen.getByRole('button', { name: /^Hyped/ })

    fireEvent.click(likeButton)
    fireEvent.click(rocketButton)

    expect(likeButton).toHaveAttribute('aria-pressed', 'true')
    expect(rocketButton).toHaveAttribute('aria-pressed', 'true')

    // First toggle resolves AFTER second toggle was issued with stale mine=['like'].
    await act(async () => {
      firstToggle.resolve({
        ok: true,
        json: async () => ({
          stats: { views: 5, reactions: { like: 2, love: 0, rocket: 0, game: 0 } },
          mine: ['like'],
        }),
      })
      await Promise.resolve()
    })

    // Must not clobber the newer rocket optimistic state.
    expect(rocketButton).toHaveAttribute('aria-pressed', 'true')

    // Second toggle resolves with final server state.
    await act(async () => {
      secondToggle.resolve({
        ok: true,
        json: async () => ({
          stats: { views: 5, reactions: { like: 2, love: 0, rocket: 1, game: 0 } },
          mine: ['like', 'rocket'],
        }),
      })
      await Promise.resolve()
    })

    expect(likeButton).toHaveAttribute('aria-pressed', 'true')
    expect(rocketButton).toHaveAttribute('aria-pressed', 'true')
    expect(rocketButton).toHaveTextContent('1')
  })
})
