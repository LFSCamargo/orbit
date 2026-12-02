/** Per-game compression tracking and active progress. */
export interface CompressionStatus {
  enabled: boolean
  running: boolean
  /** True while compressing, false while decompressing. */
  compressing: boolean
  gamesDone: number
  gamesTotal: number
  currentTitle: string | null
  bytesDone: number
  bytesTotal: number
  /** Disk space saved; negative while decompressing gives it back. */
  savedBytes: number
  skippedGames: number
  error: string | null
  /** Canonical install roots currently tracked as compressed. */
  compressedRoots?: string[]
}

export interface CompressionTarget {
  root: string
  compressed: boolean
  codec: 'apfs'
  filesystemIndependent: boolean
  ready?: boolean
  setupHint?: string | null
}
