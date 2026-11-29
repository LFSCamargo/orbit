import type { SteamDownloadPlatform } from '@/types/downloads'
import type { LibraryEntry, LibraryRunInfo } from '@/types/library'

export function isPlaceholderDescription(value?: string | null) {
  const text = value?.trim()
  if (!text) return true
  const lower = text.toLowerCase()
  return (
    lower.startsWith('imported from') ||
    lower.startsWith('gamehub shortcut') ||
    lower.startsWith('manually added')
  )
}

export function overlayCatalogCopy(
  entry: LibraryEntry,
  catalog: {
    description?: string | null
    minimumRequirements?: string | null
    recommendedRequirements?: string | null
    protonTier?: string | null
  },
) {
  entry.owned = true
  if (
    isPlaceholderDescription(entry.game.description) &&
    catalog.description &&
    !isPlaceholderDescription(catalog.description)
  ) {
    entry.game.description = catalog.description
  }
  const runInfo: LibraryRunInfo = {
    minimum: catalog.minimumRequirements ?? null,
    recommended: catalog.recommendedRequirements ?? null,
    protonTier: catalog.protonTier ?? null,
  }
  if (!entry.runInfo && (runInfo.minimum || runInfo.recommended || runInfo.protonTier)) {
    entry.runInfo = runInfo
  }
  return entry
}

export function selectInstallation(entry: LibraryEntry) {
  if (entry.preferredInstallationId) {
    const preferred = entry.installations.find(
      (item) => item.id === entry.preferredInstallationId,
    )
    if (preferred) return preferred
  }
  return entry.installations.find((item) => item.available) ?? entry.installations[0]
}

/** True when Steam ships a macOS build for this entry alongside Windows. */
export function entryHasMacBuild(entry: LibraryEntry): boolean {
  if (entry.hasMacBuild !== undefined) return entry.hasMacBuild
  if (entry.installations.some((item) => item.platform === 'macos')) return true
  return entry.installations.length === 0 && entry.game.platform === 'macos'
}

/** Platforms currently installed and available on disk for this title. */
export function installedSteamPlatforms(entry: LibraryEntry): SteamDownloadPlatform[] {
  const platforms: SteamDownloadPlatform[] = []
  if (entry.installations.some((item) => item.available && item.platform === 'macos')) {
    platforms.push('macos')
  }
  if (entry.installations.some((item) => item.available && item.platform === 'windows')) {
    platforms.push('windows')
  }
  return platforms
}

/**
 * When one Steam platform is already installed and the other build is
 * available to download, returns that missing platform; otherwise null.
 */
export function alternateDownloadPlatform(
  entry: LibraryEntry,
): SteamDownloadPlatform | null {
  if (!entry.steamAppId || entry.game.provider !== 'steam') return null
  const installed = installedSteamPlatforms(entry)
  if (installed.length !== 1) return null
  if (installed[0] === 'macos') return 'windows'
  if (installed[0] === 'windows' && entryHasMacBuild(entry)) return 'macos'
  return null
}

export function entryInstallStatus(entry: LibraryEntry) {
  const installation = selectInstallation(entry)
  if (installation?.available) return 'installed' as const
  if (installation) return 'unavailable' as const
  return 'not-installed' as const
}

export function entryCanSave(entry: LibraryEntry) {
  return entry.installations.some((item) => !item.gameId.startsWith('steam:'))
}

/** Disk and download size of the installation that would launch. O(installations). */
export function entrySizes(entry: LibraryEntry): {
  diskBytes: number | null
  downloadBytes: number | null
} {
  const installation = selectInstallation(entry)
  if (!installation) {
    return {
      diskBytes: entry.game.installSizeBytes ?? null,
      downloadBytes: null,
    }
  }
  return {
    diskBytes: installation.sizeBytes ?? entry.game.installSizeBytes ?? null,
    downloadBytes: installation.downloadSizeBytes ?? null,
  }
}

/** Game files Orbit downloaded itself (per-game container or legacy Steam folder). */
export function isOrbitManagedDownload(path: string | null | undefined) {
  return Boolean(
    path?.includes('/containers/games/') || path?.includes('/steam-windows/games/'),
  )
}

/** Windows game files Orbit may delete: its own downloads, or a Steam library
 * folder (`steamapps/common`), never the Steam client's `steam-windows` prefix. */
function isUninstallablePath(path: string | null | undefined) {
  if (!path) return false
  if (isOrbitManagedDownload(path)) return true
  return path.includes('/steamapps/common/') && !path.includes('/steam-windows/')
}

/** The Steam app id when Orbit may uninstall this title's Windows install. */
export function uninstallAppId(entry: LibraryEntry): string | null {
  if (!entry.steamAppId) return null
  const removable = entry.installations.some(
    (item) =>
      item.available && item.launchType === 'wine' && isUninstallablePath(item.path),
  )
  return removable ? entry.steamAppId : null
}
