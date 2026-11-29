import { describe, expect, it } from 'vitest'
import { canonicalUrl } from '@/lib/seo'
import { metadata } from '../page'

describe('/blog metadata', () => {
  it('uses an absolute canonical URL for /blog', () => {
    expect(metadata.alternates?.canonical).toBe(canonicalUrl('/blog'))
  })
})
