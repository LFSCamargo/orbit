import { useState } from 'react'
import { useQuery, useQueryClient } from '@tanstack/react-query'
import brandIcon from '@/assets/brand/app-icon.png'
import { appIconPreview } from '@/lib/appIcons'
import { getAppIcons, setAppIcon } from '@/lib/tauri'

const APP_ICON_QUERY = ['app-icon'] as const

/** The app icon Orbit shows in the Dock and Finder, its preview for in-app
 * branding, and choosing another one (saved and applied by Rust at once). */
export function useAppIcon() {
  const queryClient = useQueryClient()
  const [error, setError] = useState('')
  const { data } = useQuery({
    queryKey: APP_ICON_QUERY,
    queryFn: getAppIcons,
    staleTime: Infinity,
  })

  const select = async (id: string) => {
    try {
      queryClient.setQueryData(APP_ICON_QUERY, await setAppIcon(id))
      setError('')
    } catch (caught) {
      setError(String(caught))
    }
  }

  return {
    state: data ?? null,
    preview: data ? appIconPreview(data.selected, data.devMode) : brandIcon,
    error,
    select,
  }
}
