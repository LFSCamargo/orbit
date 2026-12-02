import { useEffect } from 'react'
import { listen } from '@tauri-apps/api/event'
import { useQuery, useQueryClient, type QueryClient } from '@tanstack/react-query'
import { isTauriRuntime } from '@/lib/devMockApi'
import { getDownloadQueue } from '@/lib/tauri'
import type { DownloadQueue } from '@/types/downloads'

const QUEUE_KEY = ['download-queue'] as const
const EMPTY: DownloadQueue = { active: null, pending: [] }

interface QueueSubscription {
  refs: number
  active: boolean
  unlisten?: () => void
}

/** Reference-counted singleton listener per QueryClient so concurrent consumers share one IPC listener. */
const subscriptions = new WeakMap<QueryClient, QueueSubscription>()

function acquireQueueListener(client: QueryClient): () => void {
  let entry = subscriptions.get(client)
  if (!entry) {
    const created: QueueSubscription = { refs: 0, active: true }
    subscriptions.set(client, created)
    entry = created
    void listen<DownloadQueue>('download-queue-changed', ({ payload }) => {
      client.setQueryData(QUEUE_KEY, payload)
    })
      .then((stop) => {
        if (created.active) created.unlisten = stop
        else stop()
      })
      .catch(() => undefined)
  }
  entry.refs += 1
  let released = false
  return () => {
    if (released) return
    released = true
    entry.refs -= 1
    if (entry.refs <= 0) {
      entry.active = false
      entry.unlisten?.()
      if (subscriptions.get(client) === entry) {
        subscriptions.delete(client)
      }
    }
  }
}

/** The native download queue, kept live by a shared `download-queue-changed` listener. */
export function useDownloadQueue() {
  const client = useQueryClient()
  const query = useQuery({ queryKey: QUEUE_KEY, queryFn: getDownloadQueue })
  useEffect(() => {
    if (!isTauriRuntime()) return
    return acquireQueueListener(client)
  }, [client])
  return query.data ?? EMPTY
}

/** 1-based place of a waiting download title, or null when it is not waiting. */
export function queuePosition(queue: DownloadQueue, appId: string | null): number | null {
  if (!appId) return null
  const index = queue.pending.findIndex(
    (item) => item.appId === appId && (!item.kind || item.kind === 'download'),
  )
  return index < 0 ? null : index + 1
}

/** Whether a specific game folder is actively compressing/decompressing or waiting in the queue. */
export function compressionQueueState(
  queue: DownloadQueue,
  root: string | null | undefined,
): 'active' | 'queued' | null {
  if (!root) return null
  const matches = (item: DownloadQueue['active']) =>
    Boolean(
      item &&
      (item.kind === 'compress' || item.kind === 'decompress') &&
      item.targetRoot === root,
    )
  if (matches(queue.active)) return 'active'
  if (queue.pending.some(matches)) return 'queued'
  return null
}
