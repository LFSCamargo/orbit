/** Return the validated `https:` URL href, or null for any other scheme or malformed URL. */
export function safeHttpsUrl(url?: string | null): string | null {
  if (!url) return null
  try {
    const parsed = new URL(url)
    return parsed.protocol === 'https:' ? parsed.href : null
  } catch {
    return null
  }
}
