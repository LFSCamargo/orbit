import { act, cleanup, renderHook, waitFor } from '@testing-library/react'
import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import type { ReactNode } from 'react'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'

vi.mock('@/lib/toast', () => ({ notify: { error: vi.fn() } }))
const runtime = vi.hoisted(() => ({ isTauri: true }))
vi.mock('@/lib/devMockApi', () => ({ isTauriRuntime: () => runtime.isTauri }))

import { listen } from '@tauri-apps/api/event'
import { notify } from '@/lib/toast'
import { useSessionEvents } from '../useSessionEvents'

const callbacks = vi.hoisted(
  () => new Map<string, (event: { payload: { message: string } }) => void>(),
)
vi.mock('@tauri-apps/api/event', () => ({
  listen: vi.fn(
    async (name: string, cb: (event: { payload: { message: string } }) => void) => {
      callbacks.set(name, cb)
      return () => callbacks.delete(name)
    },
  ),
}))

function wrapper({ children }: { children: ReactNode }) {
  const client = new QueryClient()
  return <QueryClientProvider client={client}>{children}</QueryClientProvider>
}

beforeEach(() => {
  runtime.isTauri = true
  callbacks.clear()
  vi.mocked(listen).mockClear()
})

afterEach(cleanup)

it('shows runtime errors in the existing toast instead of losing them in the console', async () => {
  renderHook(useSessionEvents, { wrapper })
  await waitFor(() => expect(callbacks.has('game-session-error')).toBe(true))
  act(() =>
    callbacks.get('game-session-error')?.({
      payload: { message: 'Windows game exited with code 7.' },
    }),
  )
  expect(notify.error).toHaveBeenCalledWith({
    title: 'The game stopped',
    message: 'Windows game exited with code 7.',
  })
})

it('immediately unregisters listeners that resolve after unmount', async () => {
  const resolvers: Array<(stop: () => void) => void> = []
  const unlisteners = [vi.fn(), vi.fn(), vi.fn()]
  vi.mocked(listen).mockImplementation(
    () =>
      new Promise<() => void>((resolve) => {
        resolvers.push(resolve)
      }),
  )

  const view = renderHook(useSessionEvents, { wrapper })
  expect(resolvers).toHaveLength(3)
  view.unmount()

  resolvers.forEach((resolve, index) => resolve(unlisteners[index]!))
  await waitFor(() => {
    for (const unlisten of unlisteners) expect(unlisten).toHaveBeenCalledTimes(1)
  })
})

it('skips registering Tauri listeners outside the Tauri runtime', () => {
  runtime.isTauri = false
  renderHook(useSessionEvents, { wrapper })
  expect(listen).not.toHaveBeenCalled()
})
