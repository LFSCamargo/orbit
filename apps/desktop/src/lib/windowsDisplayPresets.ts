import type { CompatibilitySettings } from '@/types/runtime'

export const WINDOWS_DISPLAY_PRESETS = [
  { id: '1080p', resolutionWidth: 1920, resolutionHeight: 1080 },
  { id: '900p', resolutionWidth: 1600, resolutionHeight: 900 },
  { id: '720p', resolutionWidth: 1280, resolutionHeight: 720 },
] as const

type DisplaySettings = Pick<
  CompatibilitySettings,
  'resolution' | 'resolutionWidth' | 'resolutionHeight'
>

export function windowsDisplayPreset(settings: DisplaySettings) {
  return (
    WINDOWS_DISPLAY_PRESETS.find(
      ({ resolutionWidth, resolutionHeight }) =>
        settings.resolution === 'custom' &&
        settings.resolutionWidth === resolutionWidth &&
        settings.resolutionHeight === resolutionHeight,
    ) ?? WINDOWS_DISPLAY_PRESETS[0]
  )
}
