import type { GameProvider } from './game'

export interface XboxDeviceStart {
  userCode: string
  verificationUri: string
  intervalSeconds: number
  expiresInSeconds: number
}

export interface XcloudIceCandidate {
  candidate: string
  sdpMid: string | null
  sdpMLineIndex: number | null
}

export interface XcloudStreamState {
  /** Microsoft's state: Provisioning, WaitingForResources, ReadyToConnect, Provisioned, Failed. */
  state: string
  error: string | null
}

export interface XcloudStreamStatus {
  market: string
  /** Region Microsoft picks by default. */
  region: string
  regions: string[]
}

/** How much the player buffers video to even out frame pacing. */
export type StreamSmoothing = 'lowLatency' | 'balanced' | 'smooth'

/** Settings → Xbox → Cloud settings (`xcloud_stream_settings`). */
export interface CloudStreamSettings {
  /** Frame rate, bitrate, drops, jitter, loss and latency over the stream. */
  showDiagnostics: boolean
  /** macOS treats Orbit as latency-critical while a stream plays. */
  prioritizeStream: boolean
  /** The display does not sleep while a stream plays. */
  keepDisplayAwake: boolean
  smoothing: StreamSmoothing
  rumble: boolean
  /** `fit` shows the whole picture; `fill` crops it to the screen. */
  videoFit: 'fit' | 'fill'
}

export const DEFAULT_CLOUD_STREAM_SETTINGS: CloudStreamSettings = {
  showDiagnostics: false,
  prioritizeStream: true,
  keepDisplayAwake: true,
  smoothing: 'lowLatency',
  rumble: true,
  videoFit: 'fit',
}

export interface XboxAccount {
  gamertag: string
  xuid: string
}

export interface XboxDevicePoll {
  done: boolean
  account: XboxAccount | null
}

export interface XcloudCatalogItem {
  productId: string
  title: string
  xboxTitleId: string | null
  coverUrl: string | null
  heroUrl: string | null
  logoUrl: string | null
  launchUrl: string
  /** Set once the title has been played through Orbit. */
  libraryGameId: string | null
  /** Other providers that already have this title. */
  alsoOn: GameProvider[]
}

export interface XcloudCatalog {
  market: string
  fetchedAt: string | null
  stale: boolean
  error: string | null
  items: XcloudCatalogItem[]
}
