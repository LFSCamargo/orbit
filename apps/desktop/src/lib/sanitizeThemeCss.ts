const DEFAULT_FONT = '-apple-system'
const FONT_ALLOWLIST_RE = /^[a-zA-Z0-9 _-]{1,64}$/
const CSS_LENGTH_RE = /^(\d+(?:\.\d+)?)(px|rem)$/
const CSS_DURATION_RE = /^(\d+(?:\.\d+)?)(ms|s)$/
const EASING_KEYWORDS = new Set(['linear', 'ease', 'ease-in', 'ease-out', 'ease-in-out'])
const CUBIC_BEZIER_RE =
  /^cubic-bezier\(\s*(-?\d+(?:\.\d+)?)\s*,\s*(-?\d+(?:\.\d+)?)\s*,\s*(-?\d+(?:\.\d+)?)\s*,\s*(-?\d+(?:\.\d+)?)\s*\)$/

/** Sanitize an untrusted theme font family name to a bounded allowlist. O(n). */
export function sanitizeThemeFont(value: unknown, fallback = DEFAULT_FONT): string {
  if (typeof value !== 'string') return fallback
  // Strip quotes, newlines, and ASCII control characters before allowlist check.
  const cleaned = value.replace(/["'\\\r\n\u0000-\u001f\u007f]/g, '').trim()
  return FONT_ALLOWLIST_RE.test(cleaned) ? cleaned : fallback
}

/** Validate a bounded CSS px/rem length for theme radii and blur values. O(1). */
export function sanitizeThemeLength(
  value: unknown,
  {
    maxPx,
    maxRem,
    fallback,
  }: {
    maxPx: number
    maxRem: number
    fallback: string
  },
): string {
  if (typeof value !== 'string') return fallback
  const trimmed = value.trim()
  if (trimmed === '0') return '0px'
  const match = CSS_LENGTH_RE.exec(trimmed)
  if (!match) return fallback
  const amount = Number(match[1])
  const unit = match[2]
  if (!Number.isFinite(amount) || amount < 0) return fallback
  if (unit === 'px' && amount <= maxPx) return trimmed
  if (unit === 'rem' && amount <= maxRem) return trimmed
  return fallback
}

/** Validate a bounded CSS transition duration (`0s`-`2s` or `0ms`-`2000ms`). O(1). */
export function sanitizeThemeDuration(value: unknown, fallback = '0.4s'): string {
  if (typeof value !== 'string') return fallback
  const trimmed = value.trim()
  const match = CSS_DURATION_RE.exec(trimmed)
  if (!match) return fallback
  const amount = Number(match[1])
  const unit = match[2]
  if (!Number.isFinite(amount) || amount < 0) return fallback
  if (unit === 's' && amount <= 2) return trimmed
  if (unit === 'ms' && amount <= 2000) return trimmed
  return fallback
}

/** Validate a CSS easing keyword or numeric `cubic-bezier(x1, y1, x2, y2)`. O(1). */
export function sanitizeThemeEasing(
  value: unknown,
  fallback = 'cubic-bezier(0.16, 1, 0.3, 1)',
): string {
  if (typeof value !== 'string') return fallback
  const trimmed = value.trim()
  if (EASING_KEYWORDS.has(trimmed)) return trimmed
  const match = CUBIC_BEZIER_RE.exec(trimmed)
  if (!match) return fallback
  const coords = [Number(match[1]), Number(match[2]), Number(match[3]), Number(match[4])]
  if (coords.some((n) => !Number.isFinite(n))) return fallback
  const [x1, y1, x2, y2] = coords
  if (x1 < 0 || x1 > 1 || x2 < 0 || x2 > 1 || Math.abs(y1) > 10 || Math.abs(y2) > 10) {
    return fallback
  }
  return `cubic-bezier(${x1}, ${y1}, ${x2}, ${y2})`
}
