import { useEffect } from 'react'
import { listen } from '@tauri-apps/api/event'
import { useQueryClient } from '@tanstack/react-query'
import { isTauriRuntime } from '@/lib/devMockApi'
import type { CompressionStatus } from '@/types/compression'

export const COMPRESSION_QUERY = ['game-compression'] as const

/** 0-100 across active compression bytes when known. */
export function compressionPercent(status: CompressionStatus): number | null {
  if (status.gamesTotal === 0) return null
  const current = status.bytesTotal > 0 ? status.bytesDone / status.bytesTotal : 0
  const done = Math.min(status.gamesTotal, status.gamesDone + current)
  return Math.round((done / status.gamesTotal) * 100)
}

/**
 * Mount once: keeps the compression query fresh and invalidates storage/install
 * size queries when a compression pass finishes. Live progress and completion
 * toasts are shown through the shared Downloads tracker (`useDownloadToasts`).
 */
export function useCompressionEvents() {
  const client = useQueryClient()
  useEffect(() => {
    if (!isTauriRuntime()) return
    let active = true
    let stop: (() => void) | null = null
    let previous: CompressionStatus | null = null
    void listen<CompressionStatus>('game-compression-progress', ({ payload }) => {
      if (previous?.running && !payload.running) {
        void client.invalidateQueries({ queryKey: ['storage-overview'] })
        void client.invalidateQueries({ queryKey: ['install-sizes'] })
        void client.invalidateQueries({ queryKey: ['compression-target'] })
      }
      previous = payload
      client.setQueryData(COMPRESSION_QUERY, payload)
    })
      .then((unlisten) => {
        if (active) stop = unlisten
        else unlisten()
      })
      .catch(() => undefined)
    return () => {
      active = false
      stop?.()
    }
  }, [client])
}
