import { afterEach, describe, expect, it, vi } from 'vitest'
import { shorten } from '../card'

afterEach(() => {
  vi.doUnmock('node:fs/promises')
  vi.resetModules()
})

describe('shorten', () => {
  it('keeps short text and cuts long text at a word boundary', () => {
    expect(shorten('Short line', 40)).toBe('Short line')
    expect(
      shorten('Orbit Wine containers, Xbox Cloud Gaming, DLSS-class upscaling', 50),
    ).toBe('Orbit Wine containers, Xbox Cloud Gaming…')
  })
})

describe('renderOgCard asset cache', () => {
  it('clears the cached promise when reading assets fails transiently', async () => {
    let calls = 0
    vi.resetModules()
    const readFile = vi.fn(async () => {
      calls += 1
      throw new Error(`read failure #${calls}`)
    })
    vi.doMock('node:fs/promises', () => ({
      default: { readFile },
      readFile,
    }))

    const { renderOgCard } = await import('../card')
    const props = { variant: 'landing' as const, title: [[{ text: 'Orbit' }]] }

    await expect(renderOgCard(props)).rejects.toThrow('read failure #')
    const afterFirst = calls
    await expect(renderOgCard(props)).rejects.toThrow('read failure #')
    expect(calls).toBeGreaterThan(afterFirst)
  })
})
