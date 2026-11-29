import { formatBytes } from '@/lib/format'
import { archLabel } from '@/lib/labels'
import {
  isSafeDownloadUrl,
  isSafeReleaseUrl,
  primaryDownload,
  type Release,
} from '@/lib/releases'
import { RELEASES_URL } from '@/lib/site'
import { buttonClass } from '@/components/ui/button'
import { AppleIcon } from './AppleIcon'

interface DownloadButtonProps {
  release: Release | undefined
  compact?: boolean
}

/** "Download for Mac": the release's Apple Silicon disk image, with its
 * version, architecture and size; GitHub when there is no Mac file. */
export function DownloadButton({ release, compact = false }: DownloadButtonProps) {
  const asset = release ? primaryDownload(release) : undefined
  const safeAssetUrl = asset && isSafeDownloadUrl(asset.url) ? asset.url : undefined
  const safeReleaseUrl =
    release && isSafeReleaseUrl(release.htmlUrl) ? release.htmlUrl : RELEASES_URL

  if (!release || !asset || !safeAssetUrl) {
    return (
      <a
        href={safeReleaseUrl}
        rel="noopener noreferrer"
        className={buttonClass({ size: compact ? 'md' : 'lg' })}
      >
        <AppleIcon />
        Get Orbit for Mac on GitHub
      </a>
    )
  }

  const details = [`v${release.version}`, archLabel(asset.arch), formatBytes(asset.size)]
    .filter(Boolean)
    .join(' · ')

  return (
    <a
      href={safeAssetUrl}
      rel="noopener noreferrer"
      className={buttonClass({
        size: compact ? 'md' : 'lg',
        className: compact ? undefined : 'py-2.5',
      })}
    >
      <AppleIcon />
      <span className="flex flex-col items-start leading-tight">
        <span>Download for Mac</span>
        {!compact && <span className="text-xs font-medium text-white/80">{details}</span>}
      </span>
    </a>
  )
}
