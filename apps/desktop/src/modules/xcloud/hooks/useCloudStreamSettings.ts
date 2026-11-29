import { useQuery, useQueryClient } from '@tanstack/react-query'
import { getCloudStreamSettings, setCloudStreamSettings } from '@/lib/tauri'
import { DEFAULT_CLOUD_STREAM_SETTINGS, type CloudStreamSettings } from '@/types/xcloud'

const CLOUD_STREAM_QUERY = ['xcloud-stream-settings'] as const

/** Settings → Xbox → Cloud settings, shared by the Settings panel and the
 * player (which applies changes to a running stream). Saved through Rust. */
export function useCloudStreamSettings() {
  const queryClient = useQueryClient()
  const { data, isPending } = useQuery({
    queryKey: CLOUD_STREAM_QUERY,
    queryFn: getCloudStreamSettings,
    staleTime: Infinity,
  })

  const save = async (patch: Partial<CloudStreamSettings>) => {
    const current =
      queryClient.getQueryData<CloudStreamSettings>(CLOUD_STREAM_QUERY) ??
      DEFAULT_CLOUD_STREAM_SETTINGS
    queryClient.setQueryData(
      CLOUD_STREAM_QUERY,
      await setCloudStreamSettings({ ...current, ...patch }),
    )
  }

  return { settings: data ?? null, loading: isPending, save }
}
