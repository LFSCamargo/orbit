import createMDX from '@next/mdx'
import type { NextConfig } from 'next'
import { resolveSiteUrl } from './src/lib/siteUrl'

/** Files read at request time (changelog pages, social images) are traced into
 * the server bundle so revalidation works off the build machine too. */
const CHANGELOG_SOURCES = ['../../CHANGELOG.md', '../../.github/release-notes/**']
const OG_ASSETS = ['./src/og/assets/**']

const isProd = process.env.NODE_ENV === 'production'

const CONTENT_SECURITY_POLICY = [
  "default-src 'self'",
  `script-src 'self' 'unsafe-inline'${isProd ? '' : " 'unsafe-eval'"}`,
  "style-src 'self' 'unsafe-inline'",
  "img-src 'self' data: blob:",
  "font-src 'self' data:",
  "media-src 'self'",
  "connect-src 'self' blob: data:",
  "worker-src 'self' blob:",
  "object-src 'none'",
  "base-uri 'self'",
  "form-action 'self'",
  "frame-ancestors 'none'",
  ...(isProd ? ['upgrade-insecure-requests'] : []),
].join('; ')

const SECURITY_HEADERS = [
  { key: 'Content-Security-Policy', value: CONTENT_SECURITY_POLICY },
  { key: 'X-Content-Type-Options', value: 'nosniff' },
  { key: 'X-Frame-Options', value: 'DENY' },
  { key: 'Referrer-Policy', value: 'strict-origin-when-cross-origin' },
  { key: 'Permissions-Policy', value: 'camera=(), microphone=(), geolocation=()' },
  {
    key: 'Strict-Transport-Security',
    value: 'max-age=63072000; includeSubDomains; preload',
  },
]

const nextConfig: NextConfig = {
  poweredByHeader: false,
  // Resolved once at build: Netlify and Vercel expose their deploy variables to
  // the build, not always to the functions that render pages later.
  env: { ORBIT_SITE_URL: resolveSiteUrl(process.env) },
  pageExtensions: ['ts', 'tsx', 'mdx'],
  async headers() {
    return [{ source: '/(.*)', headers: SECURITY_HEADERS }]
  },
  outputFileTracingIncludes: {
    '/changelog': [...CHANGELOG_SOURCES, ...OG_ASSETS],
    '/changelog/**': [...CHANGELOG_SOURCES, ...OG_ASSETS],
    '/sitemap.xml': CHANGELOG_SOURCES,
    '/**': OG_ASSETS,
  },
}

const withMDX = createMDX({})

export default withMDX(nextConfig)
