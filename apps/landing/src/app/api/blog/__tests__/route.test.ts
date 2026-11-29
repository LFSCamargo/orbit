import { NextRequest } from 'next/server'
import { describe, expect, it } from 'vitest'
import { GET, POST } from '../[slug]/route'

const SLUG = 'introducing-the-orbit-blog'
const context = (slug: string) => ({ params: Promise.resolve({ slug }) })

function request(body: unknown, cookie = '') {
  return new NextRequest(`http://localhost/api/blog/${SLUG}`, {
    method: 'POST',
    body: JSON.stringify(body),
    headers: { 'Content-Type': 'application/json', ...(cookie ? { cookie } : {}) },
  })
}

describe('/api/blog/[slug]', () => {
  it('rejects unknown posts with no-store cache headers', async () => {
    const getResponse = await GET(
      new NextRequest('http://localhost/api/blog/nope'),
      context('nope'),
    )
    expect(getResponse.status).toBe(404)
    expect(getResponse.headers.get('cache-control')).toBe('no-store')

    const postResponse = await POST(request({ action: 'view' }), context('nope'))
    expect(postResponse.status).toBe(404)
    expect(postResponse.headers.get('cache-control')).toBe('no-store')
  })

  it('counts a view once per browser window', async () => {
    const first = await POST(request({ action: 'view' }), context(SLUG))
    const { stats } = await first.json()
    const cookie = first.headers.get('set-cookie') ?? ''
    expect(cookie).toContain(`ov_${SLUG}=1`)
    expect(cookie.toLowerCase()).toContain('httponly')

    const again = await POST(request({ action: 'view' }, `ov_${SLUG}=1`), context(SLUG))
    expect((await again.json()).stats.views).toBe(stats.views)
  })

  it('adds a reaction once and removes it again', async () => {
    const added = await POST(
      request({ action: 'react', reaction: 'rocket', active: true }),
      context(SLUG),
    )
    const body = await added.json()
    expect(body.mine).toEqual(['rocket'])
    const count = body.stats.reactions.rocket

    const repeat = await POST(
      request({ action: 'react', reaction: 'rocket', active: true }, `or_${SLUG}=rocket`),
      context(SLUG),
    )
    expect((await repeat.json()).stats.reactions.rocket).toBe(count)

    const removed = await POST(
      request(
        { action: 'react', reaction: 'rocket', active: false },
        `or_${SLUG}=rocket`,
      ),
      context(SLUG),
    )
    const after = await removed.json()
    expect(after.mine).toEqual([])
    expect(after.stats.reactions.rocket).toBe(count - 1)
  })

  it('rejects unknown actions and reactions with no-store', async () => {
    const unknownAction = await POST(request({ action: 'delete' }), context(SLUG))
    expect(unknownAction.status).toBe(400)
    expect(unknownAction.headers.get('cache-control')).toBe('no-store')

    const badReaction = await POST(
      request({ action: 'react', reaction: 'evil', active: true }),
      context(SLUG),
    )
    expect(badReaction.status).toBe(400)
    expect(badReaction.headers.get('cache-control')).toBe('no-store')
  })

  it('rejects null or non-object JSON bodies with 400 and no-store', async () => {
    const nullBody = await POST(request(null), context(SLUG))
    expect(nullBody.status).toBe(400)
    expect(nullBody.headers.get('cache-control')).toBe('no-store')

    const arrayBody = await POST(request(['view']), context(SLUG))
    expect(arrayBody.status).toBe(400)
    expect(arrayBody.headers.get('cache-control')).toBe('no-store')
  })

  it('requires application/json Content-Type on POST', async () => {
    const wrongType = new NextRequest(`http://localhost/api/blog/${SLUG}`, {
      method: 'POST',
      body: JSON.stringify({ action: 'view' }),
      headers: { 'Content-Type': 'text/plain' },
    })
    const response = await POST(wrongType, context(SLUG))
    expect(response.status).toBe(415)
    expect(response.headers.get('cache-control')).toBe('no-store')
  })

  it('rejects cross-site POST requests via Sec-Fetch-Site or mismatched Origin', async () => {
    const crossSiteHeader = new NextRequest(`http://localhost/api/blog/${SLUG}`, {
      method: 'POST',
      body: JSON.stringify({ action: 'view' }),
      headers: {
        'Content-Type': 'application/json',
        'Sec-Fetch-Site': 'cross-site',
      },
    })
    const crossSiteRes = await POST(crossSiteHeader, context(SLUG))
    expect(crossSiteRes.status).toBe(403)
    expect(crossSiteRes.headers.get('cache-control')).toBe('no-store')

    const badOrigin = new NextRequest(`http://localhost/api/blog/${SLUG}`, {
      method: 'POST',
      body: JSON.stringify({ action: 'view' }),
      headers: {
        'Content-Type': 'application/json',
        Origin: 'https://evil.example',
      },
    })
    const badOriginRes = await POST(badOrigin, context(SLUG))
    expect(badOriginRes.status).toBe(403)
    expect(badOriginRes.headers.get('cache-control')).toBe('no-store')

    const sameOrigin = new NextRequest(`http://localhost/api/blog/${SLUG}`, {
      method: 'POST',
      body: JSON.stringify({ action: 'view' }),
      headers: {
        'Content-Type': 'application/json',
        Origin: 'http://localhost',
        'Sec-Fetch-Site': 'same-origin',
      },
    })
    const sameOriginRes = await POST(sameOrigin, context(SLUG))
    expect(sameOriginRes.status).toBe(200)
  })
})
