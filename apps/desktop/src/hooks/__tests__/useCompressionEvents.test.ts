import { expect, it } from 'vitest'
import type { CompressionStatus } from '@/types/compression'
import { compressionPercent } from '../useCompressionEvents'

const base: CompressionStatus = {
  enabled: false,
  running: true,
  compressing: true,
  gamesDone: 0,
  gamesTotal: 1,
  currentTitle: 'Resident Evil Requiem',
  bytesDone: 52_428_800,
  bytesTotal: 104_857_600,
  savedBytes: 0,
  skippedGames: 0,
  error: null,
}

it('calculates compression percentage across active bytes', () => {
  expect(compressionPercent(base)).toBe(50)
  expect(compressionPercent({ ...base, gamesDone: 1, gamesTotal: 4 })).toBe(38)
  expect(compressionPercent({ ...base, gamesTotal: 0 })).toBeNull()
})
