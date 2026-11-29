import { notify } from '@/lib/toast'
import { useEffect } from 'react'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'
import { isTauriRuntime } from '@/lib/devMockApi'
import type { GameSession } from '@/types/game'
import { useSessionStore } from '@/stores/session.store'
import { useLaunchStore } from '@/stores/launch.store'
import { useQueryClient } from '@tanstack/react-query'

export function useSessionEvents() {
  const setActiveSession = useSessionStore((s) => s.setActiveSession)
  const queryClient = useQueryClient()

  useEffect(() => {
    if (!isTauriRuntime()) return
    let disposed = false
    const unlisteners: UnlistenFn[] = []
    const register = (subscription: Promise<UnlistenFn>) => {
      void subscription
        .then((unlisten) => {
          if (disposed) unlisten()
          else unlisteners.push(unlisten)
        })
        .catch(() => undefined)
    }

    register(
      listen<GameSession>('game-session-started', (event) => {
        setActiveSession(event.payload)
        void queryClient.invalidateQueries({ queryKey: ['games'] })
        void queryClient.invalidateQueries({ queryKey: ['active-session'] })
      }),
    )
    register(
      listen<GameSession>('game-session-ended', () => {
        setActiveSession(null)
        void queryClient.invalidateQueries({ queryKey: ['games'] })
        void queryClient.invalidateQueries({ queryKey: ['active-session'] })
      }),
    )
    register(
      listen<{ message: string }>('game-session-error', (event) => {
        const launch = useLaunchStore.getState().launch
        if (launch && !launch.failed) {
          useLaunchStore
            .getState()
            .fail(launch.gameId, launch.step, event.payload.message)
        } else if (!launch) {
          notify.error({ title: 'The game stopped', message: event.payload.message })
        }
        void queryClient.invalidateQueries({ queryKey: ['active-session'] })
      }),
    )

    return () => {
      disposed = true
      for (const unlisten of unlisteners) unlisten()
    }
  }, [queryClient, setActiveSession])
}
