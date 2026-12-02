import { useEffect, useRef, useState } from 'react'
import { createPortal } from 'react-dom'
import { useQuery, useQueryClient } from '@tanstack/react-query'
import { AnimatePresence, motion } from 'framer-motion'
import { clsx } from 'clsx'
import { FolderPlus, HardDrive, Laptop, Monitor, Plus, X } from 'lucide-react'
import { Focusable } from '@/components/focus/Focusable'
import { useOverlayBack } from '@/controllers/overlayStack'
import { useModalFocus } from '@/hooks/useModalFocus'
import { open as openPanel } from '@/lib/dialog'
import { useDownloadStore } from '@/lib/downloadProgress'
import { formatBytes } from '@/lib/format'
import {
  errorText,
  initialLocation,
  INSTALL_LOCATIONS_KEY,
  spaceCaption,
} from '@/lib/installLocations'
import {
  addInstallLocation,
  enqueueSteamDownload,
  listInstallLocations,
  removeInstallLocation,
} from '@/lib/tauri'
import { notify } from '@/lib/toast'
import { useUiStore } from '@/stores/ui.store'
import type { InstallLocation, SteamDownloadPlatform } from '@/types/downloads'

const GROUP = 'install-location'

export { initialLocation, spaceCaption }

/** A Steam title about to join the download queue. */
export type InstallRequest = {
  appId: string
  title: string
  /** Steam ships a macOS build alongside Windows. */
  hasMacBuild?: boolean
  /** Alias for `hasMacBuild` kept for older callers. */
  native?: boolean
  /** Platforms already installed for this title. */
  installedPlatforms?: SteamDownloadPlatform[]
  /** Platform to preselect when opening the dialog. */
  initialPlatform?: SteamDownloadPlatform
  /** Estimated macOS build size in bytes, when known. */
  macInstallSizeBytes?: number | null
  /** Estimated Windows build size in bytes, when known. */
  windowsInstallSizeBytes?: number | null
  /** Whether Valve's Steam for Mac app is installed (defaults to true when unknown). */
  macSteamInstalled?: boolean
  /** Whether Orbit's Steam for Windows session is signed in (defaults to true when unknown). */
  windowsSignedIn?: boolean
}

/** Chooses the initial build platform when opening the install sheet. O(1). */
function initialInstallPlatform(game: InstallRequest): SteamDownloadPlatform {
  if (game.initialPlatform) return game.initialPlatform
  const hasMac = Boolean(game.hasMacBuild ?? game.native)
  if (!hasMac) return 'windows'
  const installed = new Set(game.installedPlatforms ?? [])
  if (installed.has('macos') && !installed.has('windows')) return 'windows'
  if (installed.has('windows') && !installed.has('macos')) return 'macos'
  if (game.macSteamInstalled === false) return 'windows'
  return 'macos'
}

/**
 * Asks which version (macOS or Windows, when both exist) and where to install
 * a Steam game before it joins the download queue: This Mac or any folder the
 * person adds (an external drive, for example).
 */
export function InstallLocationDialog({
  game,
  onClose,
}: {
  game: InstallRequest | null
  onClose: () => void
}) {
  const open = game !== null
  const hasMacBuild = Boolean(game?.hasMacBuild ?? game?.native)
  const installedMac = Boolean(game?.installedPlatforms?.includes('macos'))
  const installedWindows = Boolean(game?.installedPlatforms?.includes('windows'))
  const macSteamInstalled = game?.macSteamInstalled !== false
  const windowsSignedIn = game?.windowsSignedIn !== false
  const canDownloadMac = hasMacBuild && macSteamInstalled && !installedMac
  const canDownloadWindows = !installedWindows

  const dialogKey = game
    ? `${game.appId}:${game.initialPlatform ?? ''}:${game.installedPlatforms?.join(',') ?? ''}:${game.hasMacBuild ?? game.native ?? ''}`
    : null
  const [pickedPlatform, setPickedPlatform] = useState<{
    key: string
    value: SteamDownloadPlatform
  } | null>(null)
  const platform: SteamDownloadPlatform =
    dialogKey && pickedPlatform?.key === dialogKey
      ? pickedPlatform.value
      : game
        ? initialInstallPlatform(game)
        : 'windows'
  const setPlatform = (value: SteamDownloadPlatform) => {
    if (dialogKey) setPickedPlatform({ key: dialogKey, value })
  }
  const isMac = platform === 'macos'
  const needsWindowsSignIn = !isMac && !windowsSignedIn

  const client = useQueryClient()
  const setScreen = useUiStore((s) => s.setScreen)
  const setSettingsTab = useUiStore((s) => s.setSettingsTab)
  const locations = useQuery({
    queryKey: INSTALL_LOCATIONS_KEY,
    queryFn: listInstallLocations,
    enabled: open && !isMac && windowsSignedIn,
  })
  const [selected, setSelected] = useState('this-mac')
  const [requestedCompression, setCompress] = useState(false)
  const [busy, setBusy] = useState(false)
  const [showPathInput, setShowPathInput] = useState(false)
  const [customPath, setCustomPath] = useState('')
  // Preselect once per opening; a refetch after adding a folder must not
  // undo the person's pick.
  const preselected = useRef<string | null>(null)

  useEffect(() => {
    if (!game) {
      preselected.current = null
      setCompress(false)
      setShowPathInput(false)
      setCustomPath('')
      return
    }
    if (locations.data && preselected.current !== game.appId) {
      preselected.current = game.appId
      setSelected(initialLocation(locations.data))
    }
  }, [game, locations.data])

  useModalFocus(open, GROUP, 'install-location-confirm')
  useOverlayBack(open, () => {
    if (!busy) onClose()
  })

  const refresh = () => client.invalidateQueries({ queryKey: INSTALL_LOCATIONS_KEY })

  const addPath = async (targetPath: string) => {
    const trimmed = targetPath.trim()
    if (!trimmed) return
    setBusy(true)
    try {
      const added = await addInstallLocation(trimmed)
      await refresh()
      setSelected(added.id)
      setCustomPath('')
      setShowPathInput(false)
    } catch (error) {
      notify.error({ title: 'Could not use that folder', message: errorText(error) })
    } finally {
      setBusy(false)
    }
  }

  const addFolder = async () => {
    const picked = await openPanel({
      directory: true,
      title: 'Choose where to install games',
    })
    if (!picked || Array.isArray(picked)) return
    await addPath(picked)
  }

  const remove = async (location: InstallLocation) => {
    try {
      await removeInstallLocation(location.id)
      if (selected === location.id) setSelected('this-mac')
      await refresh()
    } catch (error) {
      notify.error({ title: 'Could not remove the location', message: errorText(error) })
    }
  }

  const openSteamSignIn = () => {
    onClose()
    setSettingsTab('steam')
    setScreen('settings')
  }

  const apfs =
    locations.data?.find((location) => location.id === (isMac ? 'this-mac' : selected))
      ?.apfs === true
  const compress = requestedCompression && apfs
  const install = () => {
    if (!game) return
    if (needsWindowsSignIn) {
      openSteamSignIn()
      return
    }
    const key = `steam:${game.appId}`
    useDownloadStore.getState().start({ key, label: game.title, platform, compress })
    onClose()
    void enqueueSteamDownload(
      game.appId,
      isMac ? undefined : selected,
      platform,
      compress,
    )
      .then(() => refresh())
      .catch((error: unknown) => useDownloadStore.getState().fail(key, errorText(error)))
  }

  const list = locations.data ?? []
  const choice = list.find((location) => location.id === selected)
  const confirmDisabled =
    busy ||
    (isMac
      ? !canDownloadMac
      : !canDownloadWindows || (!needsWindowsSignIn && !choice?.available))

  const macSubtitle = installedMac
    ? 'Already installed'
    : !macSteamInstalled
      ? 'Requires Steam for Mac'
      : game?.macInstallSizeBytes
        ? `Steam for Mac · ${formatBytes(game.macInstallSizeBytes)}`
        : 'Steam for Mac'

  const windowsSubtitle = installedWindows
    ? 'Already installed'
    : !windowsSignedIn
      ? 'Sign in to Steam first'
      : game?.windowsInstallSizeBytes
        ? `Wine / GPTK · ${formatBytes(game.windowsInstallSizeBytes)}`
        : 'Wine / GPTK'

  const showLocations = !isMac && windowsSignedIn && !installedWindows

  // A portal keeps the sheet full-window when opened from a transformed
  // drawer, such as the Downloads sidebar.
  return createPortal(
    <AnimatePresence>
      {game && (
        <motion.div
          className="fixed inset-0 z-[100] flex items-center justify-center bg-black/70 px-6"
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0 }}
          onClick={() => {
            if (!busy) onClose()
          }}
        >
          <motion.div
            role="dialog"
            aria-modal="true"
            aria-label={`Install ${game.title}`}
            initial={{ opacity: 0, scale: 0.94, y: 18 }}
            animate={{ opacity: 1, scale: 1, y: 0 }}
            exit={{ opacity: 0, scale: 0.96 }}
            className="orbit-panel w-full max-w-md rounded-theme p-7"
            onClick={(event) => event.stopPropagation()}
          >
            <h2 className="font-display text-2xl font-semibold">Install {game.title}</h2>
            {hasMacBuild && (
              <div
                className="mt-4 grid grid-cols-2 gap-2"
                role="radiogroup"
                aria-label="Game version"
              >
                <Focusable
                  focusId="install-platform-macos"
                  group={GROUP}
                  order={0}
                  noScale
                  role="radio"
                  aria-checked={isMac}
                  disabled={!canDownloadMac || busy}
                  onClick={() => setPlatform('macos')}
                  className={clsx(
                    'orbit-glass-control flex min-w-0 items-center gap-3 rounded-card px-3.5 py-3 text-left disabled:opacity-45',
                    isMac
                      ? 'bg-orbit-accent/20 ring-2 ring-orbit-accent'
                      : 'bg-white/[0.06]',
                  )}
                >
                  <Laptop size={18} className="shrink-0 text-white/80" aria-hidden />
                  <span className="grid min-w-0 gap-0.5">
                    <span className="truncate text-sm font-semibold">macOS</span>
                    <span className="truncate text-xs text-orbit-muted">
                      {macSubtitle}
                    </span>
                  </span>
                </Focusable>
                <Focusable
                  focusId="install-platform-windows"
                  group={GROUP}
                  order={1}
                  noScale
                  role="radio"
                  aria-checked={!isMac}
                  disabled={!canDownloadWindows || busy}
                  onClick={() => setPlatform('windows')}
                  className={clsx(
                    'orbit-glass-control flex min-w-0 items-center gap-3 rounded-card px-3.5 py-3 text-left disabled:opacity-45',
                    !isMac
                      ? 'bg-orbit-accent/20 ring-2 ring-orbit-accent'
                      : 'bg-white/[0.06]',
                  )}
                >
                  <Monitor size={18} className="shrink-0 text-white/80" aria-hidden />
                  <span className="grid min-w-0 gap-0.5">
                    <span className="truncate text-sm font-semibold">Windows</span>
                    <span className="truncate text-xs text-orbit-muted">
                      {windowsSubtitle}
                    </span>
                  </span>
                </Focusable>
              </div>
            )}
            <p className="mt-3 leading-relaxed text-orbit-muted">
              {isMac
                ? 'Steam for Mac downloads the native macOS build into its own library. If Steam is open, confirm the install there. Choose Windows if the macOS build has issues on newer macOS.'
                : needsWindowsSignIn
                  ? 'Sign in to Steam in Settings → Steam to download and play the Windows version through Orbit’s compatibility layer.'
                  : 'Choose where to keep the game’s files. Other drives work too: add a folder on one.'}
            </p>
            <div
              className={clsx('mt-5 grid gap-2', !showLocations && 'hidden')}
              role="radiogroup"
              aria-label="Install location"
              aria-hidden={!showLocations || undefined}
            >
              {list.map((location, index) => {
                const checked = location.id === selected
                const Icon = location.path ? HardDrive : Laptop
                return (
                  <div key={location.id} className="flex items-center gap-2">
                    <Focusable
                      focusId={`install-location-${index}`}
                      group={GROUP}
                      order={2 + index}
                      noScale
                      role="radio"
                      aria-checked={checked}
                      disabled={!location.available || busy}
                      onClick={() => setSelected(location.id)}
                      className={clsx(
                        'orbit-glass-control flex min-w-0 flex-1 items-center gap-3 rounded-card px-4 py-3 text-left disabled:opacity-45',
                        checked
                          ? 'bg-orbit-accent/20 ring-2 ring-orbit-accent'
                          : 'bg-white/[0.06]',
                      )}
                    >
                      <Icon size={18} className="shrink-0 text-white/80" aria-hidden />
                      <span className="grid min-w-0 gap-0.5">
                        <span className="truncate text-sm font-semibold">
                          {location.label}
                        </span>
                        <span className="truncate text-xs text-orbit-muted">
                          {spaceCaption(location)}
                          {location.path ? ` · ${location.path}` : ''}
                        </span>
                      </span>
                    </Focusable>
                    {location.path &&
                      (!location.available || location.gameCount === 0) && (
                        <Focusable
                          focusId={`install-location-remove-${index}`}
                          group={GROUP}
                          order={2 + index}
                          noScale
                          aria-label={`Remove ${location.label}`}
                          disabled={busy}
                          onClick={() => void remove(location)}
                          className="grid size-9 shrink-0 place-items-center rounded-full bg-white/10 text-white/80 hover:bg-white/15"
                        >
                          <X size={14} />
                        </Focusable>
                      )}
                  </div>
                )
              })}
              <div className="flex flex-wrap gap-2">
                <Focusable
                  focusId="install-location-add"
                  group={GROUP}
                  order={2 + list.length}
                  noScale
                  disabled={busy}
                  onClick={() => void addFolder()}
                  className="flex flex-1 items-center gap-3 rounded-full border border-dashed border-white/20 px-4 py-3 text-left text-sm font-semibold text-white/85 hover:bg-white/[0.05]"
                >
                  <FolderPlus size={18} aria-hidden />
                  Add a folder…
                </Focusable>
                <Focusable
                  focusId="install-location-enter-path"
                  group={GROUP}
                  order={3 + list.length}
                  noScale
                  disabled={busy}
                  onClick={() => setShowPathInput((current) => !current)}
                  className="flex items-center gap-2 rounded-full border border-dashed border-white/20 px-4 py-3 text-sm font-semibold text-white/85 hover:bg-white/[0.05]"
                >
                  <Plus size={16} aria-hidden />
                  Enter path…
                </Focusable>
              </div>
              {showPathInput && (
                <div className="mt-1 flex items-center gap-2">
                  <input
                    aria-label="New install folder path"
                    className="orbit-input min-h-[40px] min-w-0 flex-1 rounded-full border border-white/10 bg-black/25 px-4 py-2 text-sm text-orbit-foreground placeholder:text-white/30"
                    value={customPath}
                    disabled={busy}
                    onChange={(event) => setCustomPath(event.target.value)}
                    onKeyDown={(event) => {
                      if (event.key === 'Enter') void addPath(customPath)
                    }}
                    placeholder="/Volumes/Fast Drive/Orbit"
                    spellCheck={false}
                  />
                  <Focusable
                    focusId="install-location-create-path"
                    group={GROUP}
                    order={4 + list.length}
                    noScale
                    disabled={busy || !customPath.trim()}
                    onClick={() => void addPath(customPath)}
                    className="rounded-full bg-white/15 px-4 py-2.5 text-sm font-semibold text-white hover:bg-white/20 disabled:opacity-45"
                  >
                    Add
                  </Focusable>
                </div>
              )}
            </div>
            {!needsWindowsSignIn && apfs && (
              <label className="mt-5 flex cursor-pointer items-start gap-3 rounded-card border border-white/10 bg-white/[0.04] px-4 py-3 text-left">
                <input
                  type="checkbox"
                  checked={compress}
                  disabled={busy}
                  onChange={(event) => setCompress(event.target.checked)}
                  className="mt-0.5 size-4 shrink-0 accent-orbit-accent"
                />
                <span className="grid min-w-0 gap-0.5">
                  <span className="text-sm font-semibold text-white">
                    Compress game after download
                  </span>
                  <span className="text-xs leading-snug text-orbit-muted">
                    Uses built-in APFS compression once Steam finishes installing.
                  </span>
                </span>
              </label>
            )}
            <div className="mt-7 flex justify-end gap-3">
              <Focusable
                focusId="install-location-cancel"
                group={GROUP}
                order={5 + list.length}
                disabled={busy}
                onClick={onClose}
                className="orbit-glass-control rounded-full bg-white/10 px-5 py-3 font-semibold"
              >
                Cancel
              </Focusable>
              <Focusable
                focusId="install-location-confirm"
                group={GROUP}
                order={6 + list.length}
                disabled={confirmDisabled}
                onClick={install}
                className="rounded-full bg-orbit-accent px-5 py-3 font-semibold text-white disabled:opacity-45"
              >
                {needsWindowsSignIn ? 'Sign in to Steam' : 'Install'}
              </Focusable>
            </div>
          </motion.div>
        </motion.div>
      )}
    </AnimatePresence>,
    document.body,
  )
}
