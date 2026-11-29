import { NextResponse, type NextRequest } from 'next/server'
import { findPost } from '@/content/blog/posts'
import {
  REACTIONS,
  isReaction,
  readStats,
  recordView,
  setReaction,
  type PostStats,
  type Reaction,
} from '@/lib/blog/stats'

export const dynamic = 'force-dynamic'

const VIEW_WINDOW_SECONDS = 6 * 60 * 60
const REACTIONS_MAX_AGE = 365 * 24 * 60 * 60

/** Cookie names are per post: `ov_<slug>` (recently viewed) and
 * `or_<slug>` (this browser's reactions). Slugs come from POSTS only. */
const viewCookie = (slug: string) => `ov_${slug}`
const reactionCookie = (slug: string) => `or_${slug}`

function myReactions(request: NextRequest, slug: string): Reaction[] {
  const raw = request.cookies.get(reactionCookie(slug))?.value ?? ''
  return raw.split('.').filter(isReaction)
}

function errorResponse(error: string, status: number) {
  return NextResponse.json(
    { error },
    { status, headers: { 'Cache-Control': 'no-store' } },
  )
}

function unavailable() {
  return errorResponse('Stats are unavailable right now', 503)
}

function respond(stats: PostStats, mine: Reaction[]) {
  return NextResponse.json({ stats, mine }, { headers: { 'Cache-Control': 'no-store' } })
}

function isCrossSiteRequest(request: NextRequest): boolean {
  const fetchSite = request.headers.get('sec-fetch-site')?.toLowerCase()
  if (fetchSite === 'cross-site') return true

  const origin = request.headers.get('origin')
  if (!origin) return false

  try {
    const originHost = new URL(origin).host.toLowerCase()
    const forwardedHost = request.headers
      .get('x-forwarded-host')
      ?.split(',')[0]
      ?.trim()
      .toLowerCase()
    const host = request.headers.get('host')?.toLowerCase()
    const requestHost = request.nextUrl.host.toLowerCase()
    const allowedHosts = new Set(
      [forwardedHost, host, requestHost].filter((value): value is string =>
        Boolean(value),
      ),
    )
    return !allowedHosts.has(originHost)
  } catch {
    return true
  }
}

type Context = { params: Promise<{ slug: string }> }

export async function GET(request: NextRequest, { params }: Context) {
  const { slug } = await params
  if (!findPost(slug)) return errorResponse('Not found', 404)
  return respond(await readStats(slug), myReactions(request, slug))
}

/** `{ action: 'view' }` counts a read (once per browser every six hours);
 * `{ action: 'react', reaction, active }` adds or removes this browser's reaction. */
export async function POST(request: NextRequest, { params }: Context) {
  if (isCrossSiteRequest(request)) {
    return errorResponse('Cross-site requests are not allowed', 403)
  }

  const { slug } = await params
  if (!findPost(slug)) return errorResponse('Not found', 404)

  const contentType = request.headers.get('content-type') ?? ''
  if (!contentType.toLowerCase().includes('application/json')) {
    return errorResponse('Unsupported content type', 415)
  }

  let rawBody: unknown
  try {
    rawBody = await request.json()
  } catch {
    return errorResponse('Invalid body', 400)
  }

  if (!rawBody || typeof rawBody !== 'object' || Array.isArray(rawBody)) {
    return errorResponse('Invalid body', 400)
  }
  const body = rawBody as { action?: unknown; reaction?: unknown; active?: unknown }

  const mine = myReactions(request, slug)

  if (body.action === 'view') {
    if (request.cookies.get(viewCookie(slug))) return respond(await readStats(slug), mine)
    let stats: PostStats
    try {
      stats = await recordView(slug)
    } catch {
      return unavailable()
    }
    const response = respond(stats, mine)
    response.cookies.set(viewCookie(slug), '1', {
      maxAge: VIEW_WINDOW_SECONDS,
      httpOnly: true,
      sameSite: 'lax',
      secure: process.env.NODE_ENV === 'production',
      path: '/',
    })
    return response
  }

  if (
    body.action === 'react' &&
    isReaction(body.reaction) &&
    typeof body.active === 'boolean'
  ) {
    const reaction = body.reaction
    const already = mine.includes(reaction)
    if (already === body.active) return respond(await readStats(slug), mine)
    const next = body.active
      ? [...mine, reaction]
      : mine.filter((item) => item !== reaction)
    let stats: PostStats
    try {
      stats = await setReaction(slug, reaction, body.active)
    } catch {
      return unavailable()
    }
    const response = respond(stats, next)
    response.cookies.set(
      reactionCookie(slug),
      REACTIONS.filter((r) => next.includes(r)).join('.'),
      {
        maxAge: REACTIONS_MAX_AGE,
        httpOnly: true,
        sameSite: 'lax',
        secure: process.env.NODE_ENV === 'production',
        path: '/',
      },
    )
    return response
  }

  return errorResponse('Unknown action', 400)
}
