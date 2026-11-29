import { describe, expect, it } from 'vitest'
import { appIconPreview } from '../appIcons'

describe('appIconPreview', () => {
  it('reads the production pack outside dev builds', () => {
    expect(appIconPreview('crimson', false)).toContain('app-icons/production/crimson')
  })

  it('reads the DEV MODE pack in dev builds', () => {
    expect(appIconPreview('crimson', true)).toContain('app-icons/dev/crimson')
  })

  it('shows Classic with a DEV MODE ribbon only in dev builds', () => {
    expect(appIconPreview('classic', false)).toContain('app-icons/production/classic')
    expect(appIconPreview('classic', true)).toContain('app-icons/dev/classic')
  })

  it('falls back to the brand icon for an unknown id', () => {
    expect(appIconPreview('../../secret', false)).toContain('brand/app-icon')
  })
})
