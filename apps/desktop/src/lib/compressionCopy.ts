export function singleGameCompressionCopy(options: {
  title: string
  compress: boolean
  filesystemIndependent?: boolean
  setupHint?: string | null
}) {
  if (!options.compress) {
    return {
      title: `Decompress ${options.title}?`,
      description:
        'Files in this game folder will be restored to full uncompressed size on disk. Make sure the drive has enough free space before continuing.',
      confirmLabel: 'Decompress game',
      busyLabel: 'Queueing…',
    }
  }
  return {
    title: `Compress ${options.title}?`,
    description:
      'Orbit stores this game using Apple’s built-in AFSC file compression so it takes less space on disk. Future Steam updates keep this game compressed.',
    confirmLabel: 'Compress game',
    busyLabel: 'Queueing…',
  }
}

export function isCompressibleGamePath(path: string | null | undefined): boolean {
  if (!path) return false
  const lower = path.toLowerCase()
  return (
    (lower.includes('/steamapps/common/') && !lower.includes('/steam-windows/')) ||
    lower.includes('/containers/games/steam-')
  )
}
