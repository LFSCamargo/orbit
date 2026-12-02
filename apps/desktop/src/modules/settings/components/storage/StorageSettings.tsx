import { useState } from 'react'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { RefreshCw } from 'lucide-react'
import { ConfirmDialog } from '@/components/feedback/ConfirmDialog'
import { Focusable } from '@/components/focus/Focusable'
import { UninstallDialog } from '@/components/game/UninstallDialog'
import { COMPRESSION_QUERY } from '@/hooks/useCompressionEvents'
import { compressionQueueState, useDownloadQueue } from '@/hooks/useDownloadQueue'
import { singleGameCompressionCopy } from '@/lib/compressionCopy'
import { formatBytes, formatRelativeDate } from '@/lib/format'
import {
  getGameCompression,
  removeComponent,
  removeStorageItem,
  revealPath,
  setGameFolderCompression,
} from '@/lib/tauri'
import { notify } from '@/lib/toast'
import type { StorageItem } from '@/types/storage'
import { LargestInstalls } from './LargestInstalls'
import { StorageDistribution } from './StorageDistribution'
import { StorageItemsTable } from './StorageItemsTable'
import { StorageOverviewCard } from './StorageOverviewCard'
import { StorageSkeleton } from './StorageSkeleton'
import {
  orbitRemovalDescription,
  type StorageFilter,
  type StorageSort,
} from './storageModel'
import { useStorageOverview } from './useStorageOverview'

const INVALIDATE_ON_REMOVE = [
  'storage-overview',
  'component-status',
  'active-components',
  'steam-windows-status',
  'install-locations',
]

/** Settings → Storage: what Orbit keeps on this Mac and what can be removed. */
export function StorageSettings() {
  const client = useQueryClient()
  const { overview, rescan } = useStorageOverview()
  const [filter, setFilter] = useState<StorageFilter>('all')
  const [query, setQuery] = useState('')
  const [sort, setSort] = useState<StorageSort>('size')
  const [uninstalling, setUninstalling] = useState<StorageItem | null>(null)
  const [removing, setRemoving] = useState<StorageItem | null>(null)
  const [compressTarget, setCompressTarget] = useState<{
    item: StorageItem
    enable: boolean
  } | null>(null)
  const queue = useDownloadQueue()
  const compression = useQuery({
    queryKey: COMPRESSION_QUERY,
    queryFn: getGameCompression,
  })
  const toggleGameCompression = useMutation({
    mutationFn: ({ path, enable }: { path: string; enable: boolean }) =>
      setGameFolderCompression(path, enable),
    onSuccess: (next) => {
      client.setQueryData(COMPRESSION_QUERY, next)
      setCompressTarget(null)
    },
    onError: (error) => {
      notify.error({
        title: 'Could not update game compression',
        message: errorText(error),
      })
      setCompressTarget(null)
    },
  })
  const remove = useMutation({
    mutationFn: async (item: StorageItem) => {
      if (item.removal.type === 'component') {
        await removeComponent(item.removal.id, item.removal.version)
        return item.sizeBytes
      }
      if (item.removal.type === 'orbitData') {
        const freed = await removeStorageItem(item.removal.paths)
        return freed > 0 ? freed : item.sizeBytes
      }
      return 0
    },
    onSuccess: (freed, item) => {
      notify.success({
        title: `Removed ${item.name}`,
        message: `Freed ${formatBytes(freed)}.`,
      })
      for (const key of INVALIDATE_ON_REMOVE)
        void client.invalidateQueries({ queryKey: [key] })
    },
    onError: (error) =>
      notify.error({ title: 'Could not remove it', message: errorText(error) }),
    onSettled: () => setRemoving(null),
  })

  const data = overview.data
  const onRemove = (item: StorageItem) => {
    if (item.removal.type === 'game') setUninstalling(item)
    else if (item.removal.type === 'component' || item.removal.type === 'orbitData')
      setRemoving(item)
  }
  const reveal = (item: StorageItem) => {
    revealPath(item.path).catch((error: unknown) =>
      notify.error({ title: 'Could not show the folder', message: errorText(error) }),
    )
  }

  return (
    <div className="grid gap-5" data-testid="settings-storage-view">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <p className="m-0 text-[12px] text-orbit-muted">
          {data
            ? `Scanned ${formatRelativeDate(data.scannedAt).toLowerCase()}${data.truncated ? ' · sizes are approximate' : ''}`
            : 'Measuring Orbit’s folders…'}
        </p>
        <Focusable
          focusId="storage-rescan"
          group="settings-storage"
          order={0}
          noScale
          disabled={rescan.isPending || overview.isFetching}
          onClick={() => rescan.mutate()}
          className="inline-flex items-center gap-2 rounded-full bg-white/[0.08] px-3.5 py-2 text-[12px] font-semibold"
        >
          <RefreshCw
            size={14}
            className={rescan.isPending ? 'animate-spin' : undefined}
          />
          Rescan
        </Focusable>
      </div>
      {overview.error && (
        <p className="m-0 text-[13px] text-[#ffb4b4]" role="alert">
          {overview.error instanceof Error
            ? overview.error.message
            : String(overview.error)}
        </p>
      )}
      {!data && !overview.error && <StorageSkeleton />}
      {data && (
        <>
          <div className="grid gap-4 min-[1100px]:grid-cols-[minmax(0,1.6fr)_minmax(0,1fr)]">
            <StorageOverviewCard overview={data} />
            <LargestInstalls items={data.items} />
          </div>
          <StorageDistribution overview={data} />
          <StorageItemsTable
            items={data.items}
            filter={filter}
            query={query}
            sort={sort}
            compressedRoots={compression.data?.compressedRoots ?? []}
            queuedState={(path) => compressionQueueState(queue, path)}
            compressionPending={toggleGameCompression.isPending}
            onFilter={setFilter}
            onQuery={setQuery}
            onSort={setSort}
            onReveal={reveal}
            onRemove={onRemove}
            onToggleCompression={(item, enable) => setCompressTarget({ item, enable })}
          />
        </>
      )}
      <UninstallDialog
        game={
          uninstalling?.removal.type === 'game'
            ? {
                appId: uninstalling.removal.appId,
                title: uninstalling.name,
                sizeBytes: uninstalling.sizeBytes,
              }
            : null
        }
        onClose={() => setUninstalling(null)}
      />
      <ConfirmDialog
        open={removing !== null}
        title={`Remove ${removing?.name ?? ''}?`}
        description={
          removing?.removal.type === 'orbitData'
            ? orbitRemovalDescription(removing)
            : 'Games set to use this version switch to another installed one. You can download it again from Compatibility.'
        }
        confirmLabel="Remove"
        busyLabel="Removing…"
        busy={remove.isPending}
        onCancel={() => setRemoving(null)}
        onConfirm={() => {
          if (removing) remove.mutate(removing)
        }}
      />
      {(() => {
        const target = compressTarget
        const copy = target
          ? singleGameCompressionCopy({
              title: target.item.name,
              compress: target.enable,
            })
          : null
        const confirm = () => {
          if (!target) return
          toggleGameCompression.mutate({
            path: target.item.path,
            enable: target.enable,
          })
        }
        return (
          <ConfirmDialog
            open={target !== null}
            title={copy?.title ?? ''}
            description={copy?.description ?? ''}
            confirmLabel={copy?.confirmLabel ?? 'Continue'}
            busyLabel={copy?.busyLabel}
            busy={toggleGameCompression.isPending}
            onCancel={() => setCompressTarget(null)}
            onConfirm={() => void confirm()}
          />
        )
      })()}
    </div>
  )
}

function errorText(error: unknown): string {
  return error instanceof Error ? error.message : String(error)
}
