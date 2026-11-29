import { afterEach, describe, expect, it, vi } from 'vitest'

afterEach(() => {
  vi.doUnmock('node:fs/promises')
  vi.resetModules()
})

describe('getChangelog', () => {
  it('does not cache a failed read permanently', async () => {
    let calls = 0
    vi.resetModules()
    const readFile = vi.fn(async () => {
      calls += 1
      if (calls <= 4) throw new Error('transient EIO')
      return '# Changelog\n\n## [1.0.0] - 2026-11-01\n\nInitial release.\n'
    })
    vi.doMock('node:fs/promises', () => ({
      default: { readFile },
      readFile,
    }))

    const { getChangelog } = await import('../changelogSource')
    expect(await getChangelog()).toEqual([])

    const releases = await getChangelog()
    expect(releases).toHaveLength(1)
    expect(releases[0].version).toBe('1.0.0')
  })
})
