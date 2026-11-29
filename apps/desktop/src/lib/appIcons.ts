import fallbackIcon from '@/assets/brand/app-icon.png'

/** Small previews of the packs in `src-tauri/icons/app-icons/` (the Dock
 * and Finder use the full-size PNGs embedded in the Rust binary). */
const PREVIEWS = import.meta.glob<string>('@/assets/app-icons/*/*.webp', {
  eager: true,
  import: 'default',
  query: '?url',
})

/** The preview of an app icon from the running build's pack; an unknown id
 * shows the brand icon. */
export function appIconPreview(id: string, devMode: boolean): string {
  const pack = devMode ? 'dev' : 'production'
  const key = Object.keys(PREVIEWS).find((path) =>
    path.endsWith(`/app-icons/${pack}/${id}.webp`),
  )
  return key ? PREVIEWS[key] : fallbackIcon
}
