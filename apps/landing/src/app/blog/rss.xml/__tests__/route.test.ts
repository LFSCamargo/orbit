import { describe, expect, it, vi } from 'vitest'

describe('/blog/rss.xml', () => {
  it('escapes XML special characters in site metadata and URLs', async () => {
    vi.resetModules()
    vi.doMock('@/lib/seo', () => ({
      SITE_NAME: 'Orbit & <Friends>',
      absoluteUrl: (path: string) => `https://orbit.example${path}?a=1&b="2"`,
    }))
    const { GET } = await import('../route')
    const response = GET()
    expect(response.headers.get('content-type')).toBe(
      'application/rss+xml; charset=utf-8',
    )
    const xml = await response.text()
    expect(xml).toContain('<title>Orbit &amp; &lt;Friends&gt; Blog</title>')
    expect(xml).toContain(
      '<link>https://orbit.example/blog?a=1&amp;b=&quot;2&quot;</link>',
    )
    expect(xml).toContain(
      'href="https://orbit.example/blog/rss.xml?a=1&amp;b=&quot;2&quot;"',
    )
    expect(xml).not.toContain('?a=1&b=')
    vi.doUnmock('@/lib/seo')
  })
})
