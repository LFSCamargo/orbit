import { useState } from 'react'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { Archive, ArchiveRestore } from 'lucide-react'
import { ConfirmDialog } from '@/components/feedback/ConfirmDialog'
import { Focusable } from '@/components/focus/Focusable'
import { COMPRESSION_QUERY } from '@/hooks/useCompressionEvents'
import { compressionQueueState, useDownloadQueue } from '@/hooks/useDownloadQueue'
import { singleGameCompressionCopy } from '@/lib/compressionCopy'
import {
  getCompressionTarget,
  getGameCompression,
  setGameFolderCompression,
} from '@/lib/tauri'
import { notify } from '@/lib/toast'

/** Details management row to compress or decompress one installed game folder. */
export function CompressGameAction({
  path,
  title,
  disabled,
  order,
}: {
  path: string
  title: string
  disabled?: boolean
  order: number
}) {
  const client = useQueryClient()
  const [confirmOpen, setConfirmOpen] = useState(false)
  const queue = useDownloadQueue()
  const status = useQuery({
    queryKey: COMPRESSION_QUERY,
    queryFn: getGameCompression,
  })
  const targetQuery = useQuery({
    queryKey: ['compression-target', path],
    queryFn: async () =>
      typeof getCompressionTarget === 'function' ? getCompressionTarget(path) : null,
  })
  const target = targetQuery.data
  const compressed = target
    ? status.data?.compressedRoots !== undefined
      ? status.data.compressedRoots.includes(target.root)
      : target.compressed
    : false
  const queueState = compressionQueueState(queue, target?.root)
  const busy = Boolean(disabled || queueState !== null)

  const toggle = useMutation({
    mutationFn: () => setGameFolderCompression(target!.root, !compressed),
    onSuccess: (next) => {
      client.setQueryData(COMPRESSION_QUERY, next)
      setConfirmOpen(false)
    },
    onError: (error) => {
      notify.error({
        title: `Could not ${compressed ? 'decompress' : 'compress'} ${title}`,
        message: error instanceof Error ? error.message : String(error),
      })
      setConfirmOpen(false)
    },
  })

  if (!target) return null

  const confirmAction = () => toggle.mutate()
  const copy = singleGameCompressionCopy({ title, compress: !compressed })
  const subtitle = disabled
    ? 'End your session first'
    : queueState === 'active'
      ? compressed
        ? 'Decompressing in Downloads…'
        : 'Compressing in Downloads…'
      : queueState === 'queued'
        ? compressed
          ? 'Queued for decompressing'
          : 'Queued for compressing'
        : compressed
          ? 'Compressed · Restore files to full size on disk'
          : 'Shrink game files cleanly on this APFS drive'

  return (
    <>
      <Focusable
        focusId="details-compress"
        data-shape="row"
        group="details-management"
        order={order}
        noScale
        disabled={busy || toggle.isPending}
        onClick={() => setConfirmOpen(true)}
        className="disabled:cursor-not-allowed disabled:opacity-40"
      >
        {compressed ? <ArchiveRestore size={16} /> : <Archive size={16} />}
        <span>
          {compressed ? 'Decompress game' : 'Compress game'}
          <small>{subtitle}</small>
        </span>
      </Focusable>
      <ConfirmDialog
        open={confirmOpen}
        title={copy.title}
        description={copy.description}
        confirmLabel={copy.confirmLabel}
        busyLabel={copy.busyLabel}
        busy={toggle.isPending}
        onCancel={() => setConfirmOpen(false)}
        onConfirm={() => void confirmAction()}
      />
    </>
  )
}
