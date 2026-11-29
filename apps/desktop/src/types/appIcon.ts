/** One app icon Orbit offers in Settings → General. */
export interface AppIconOption {
  id: string
  name: string
}

/** The app icon picker: the icons this build offers and the chosen one. */
export interface AppIconState {
  /** A dev build (`tauri dev`, `install:macos:dev`): every icon, Classic included, wears a DEV MODE ribbon. */
  devMode: boolean
  selected: string
  icons: AppIconOption[]
}
