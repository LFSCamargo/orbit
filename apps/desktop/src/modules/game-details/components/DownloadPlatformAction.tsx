import { useState } from 'react'
import { ArrowDownToLine } from 'lucide-react'
import { Focusable } from '@/components/focus/Focusable'
import {
  InstallLocationDialog,
  type InstallRequest,
} from '@/components/game/InstallLocationDialog'
import { queuePosition, useDownloadQueue } from '@/hooks/useDownloadQueue'
import { useDownloadStore } from '@/lib/downloadProgress'
import { alternateDownloadPlatform, installedSteamPlatforms } from '@/lib/libraryEntries'
import type { LibraryEntry } from '@/types/library'

/**
 * Details management row that lets the person download the other platform's
 * Steam build (Windows when macOS is installed, or macOS when Windows is
 * installed and a macOS build exists) so both versions can coexist.
 */
export function DownloadPlatformAction({
  entry,
  signedIn,
  macSteamInstalled,
  disabled,
  order,
}: {
  entry: LibraryEntry
  signedIn: boolean
  macSteamInstalled?: boolean
  disabled?: boolean
  order: number
}) {
  const [installing, setInstalling] = useState<InstallRequest | null>(null)
  const target = alternateDownloadPlatform(entry)
  const downloadKey = entry.steamAppId ? `steam:${entry.steamAppId}` : null
  const hasActiveTask = useDownloadStore((state) => {
    if (!downloadKey) return false
    const task = state.tasks[downloadKey]
    return Boolean(task && task.progress?.phase !== 'Ready')
  })
  const queue = useDownloadQueue()
  if (!target || !entry.steamAppId) return null

  const waiting = queuePosition(queue, entry.steamAppId)
  const downloading = queue.active?.appId === entry.steamAppId || hasActiveTask
  const busy = downloading || waiting !== null
  const isWindows = target === 'windows'
  const label = isWindows ? 'Download Windows version' : 'Download macOS version'
  const caption = disabled
    ? 'End your session first'
    : downloading
      ? 'Download in progress'
      : waiting
        ? `Queued · #${waiting}`
        : isWindows
          ? 'Run via compatibility layer if the macOS build has issues'
          : 'Install the native macOS build via Steam for Mac'

  const openDialog = () => {
    if (!entry.steamAppId) return
    setInstalling({
      appId: entry.steamAppId,
      title: entry.game.title,
      hasMacBuild: true,
      installedPlatforms: installedSteamPlatforms(entry),
      initialPlatform: target,
      macInstallSizeBytes: entry.macInstallSizeBytes,
      windowsInstallSizeBytes: entry.windowsInstallSizeBytes,
      macSteamInstalled,
      windowsSignedIn: signedIn,
    })
  }

  return (
    <>
      <Focusable
        focusId="details-download-alt-platform"
        data-shape="row"
        group="details-management"
        order={order}
        noScale
        disabled={disabled || busy}
        onClick={openDialog}
        className="disabled:cursor-wait disabled:opacity-40"
      >
        <ArrowDownToLine size={16} />
        <span>
          {label}
          <small>{caption}</small>
        </span>
      </Focusable>
      <InstallLocationDialog game={installing} onClose={() => setInstalling(null)} />
    </>
  )
}
