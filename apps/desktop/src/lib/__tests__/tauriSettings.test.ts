import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { getSetting, setSetting } from '@/lib/tauri'

describe('setSetting non-Tauri localStorage protection', () => {
  const storage = new Map<string, string>()

  beforeEach(() => {
    storage.clear()
    vi.stubGlobal('localStorage', {
      getItem: (key: string) => storage.get(key) ?? null,
      setItem: (key: string, value: string) => {
        storage.set(key, value)
      },
      removeItem: (key: string) => {
        storage.delete(key)
      },
      clear: () => {
        storage.clear()
      },
    })
  })

  afterEach(() => {
    vi.unstubAllGlobals()
  })

  it('does not persist API keys into localStorage while still storing them in memory', async () => {
    await setSetting('rawgApiKey', 'rawg-secret')
    await setSetting('theGamesDbApiKey', 'tgdb-secret')
    await setSetting('steamGridDbApiKey', 'sgdb-secret')
    await setSetting('customApiKey', 'other-secret')

    expect(storage.has('orbit.rawgApiKey')).toBe(false)
    expect(storage.has('orbit.theGamesDbApiKey')).toBe(false)
    expect(storage.has('orbit.steamGridDbApiKey')).toBe(false)
    expect(storage.has('orbit.customApiKey')).toBe(false)

    expect(await getSetting<string>('rawgApiKey')).toBe('rawg-secret')
    expect(await getSetting<string>('steamGridDbApiKey')).toBe('sgdb-secret')
  })

  it('still persists non-secret settings like themeId to localStorage in mock mode', async () => {
    await setSetting('themeId', 'liquid-glass')
    expect(storage.get('orbit.themeId')).toBe('liquid-glass')
  })
})
