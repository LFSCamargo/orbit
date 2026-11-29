import { describe, expect, it } from 'vitest'
import { generateMetadata } from '../page'

describe('/download/[version] generateMetadata', () => {
  it('returns empty metadata for invalid version parameters', async () => {
    expect(
      await generateMetadata({ params: Promise.resolve({ version: '../etc' }) }),
    ).toEqual({})
    expect(
      await generateMetadata({ params: Promise.resolve({ version: 'not-a-version' }) }),
    ).toEqual({})
  })

  it('returns release metadata for valid semver versions', async () => {
    const metadata = await generateMetadata({
      params: Promise.resolve({ version: '2.6.1' }),
    })
    expect(metadata.title).toBe('Download Orbit 2.6.1')
    expect(metadata.alternates?.canonical).toContain('/download/2.6.1')
  })
})
