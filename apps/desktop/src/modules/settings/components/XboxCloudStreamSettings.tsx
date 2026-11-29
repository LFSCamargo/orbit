import { useState } from 'react'
import { Switch } from '@/components/ui/switch'
import { SkeletonBlock } from '@/components/feedback/Skeleton'
import { useCloudStreamSettings } from '@/modules/xcloud/hooks/useCloudStreamSettings'
import { smoothingSupported } from '@/modules/xcloud-player/smoothing'
import type { CloudStreamSettings, StreamSmoothing } from '@/types/xcloud'
import { ROW_DESC, ROW_TITLE, SETTINGS_ROW } from './settingsRowStyles'

type ToggleKey = 'showDiagnostics' | 'prioritizeStream' | 'keepDisplayAwake' | 'rumble'

const TOGGLES: { key: ToggleKey; title: string; description: string }[] = [
  {
    key: 'showDiagnostics',
    title: 'Diagnostics overlay',
    description:
      'Show frame rate, resolution, bitrate, dropped frames, freezes, jitter, packet loss and round trip over the stream, to see what makes it stutter.',
  },
  {
    key: 'prioritizeStream',
    title: 'Prioritize the stream',
    description:
      'Ask macOS to treat Orbit as latency-critical while a stream plays, so power saving does not delay frames or controller input. Applies when a stream starts or resumes.',
  },
  {
    key: 'keepDisplayAwake',
    title: 'Keep the display awake',
    description:
      'Controller input in a stream does not count as activity to macOS. This stops the display sleeping mid-game. Applies when a stream starts or resumes.',
  },
  {
    key: 'rumble',
    title: 'Controller rumble',
    description: 'Play the game’s vibration on your controller.',
  },
]

const SMOOTHING: { value: StreamSmoothing; label: string }[] = [
  { value: 'lowLatency', label: 'Low latency' },
  { value: 'balanced', label: 'Balanced · +40 ms' },
  { value: 'smooth', label: 'Smooth · +80 ms' },
]

const SELECT =
  'orbit-glass-control rounded-full border border-white/10 bg-white/10 px-4 py-2 text-sm text-white disabled:opacity-50'

/** Settings → Xbox → Cloud settings: how cloud games stream in Orbit's player. */
export function XboxCloudStreamSettings() {
  const { settings, save } = useCloudStreamSettings()
  const [error, setError] = useState('')
  const canSmooth = smoothingSupported()

  const update = async (patch: Partial<CloudStreamSettings>) => {
    try {
      await save(patch)
      setError('')
    } catch (caught) {
      setError(String(caught))
    }
  }

  if (!settings) {
    return (
      <div role="status" aria-label="Loading cloud settings" className="grid gap-4">
        {[0, 1, 2].map((index) => (
          <SkeletonBlock key={index} className="h-14 rounded-card" />
        ))}
      </div>
    )
  }

  return (
    <div className="flex flex-col gap-6">
      {TOGGLES.map(({ key, title, description }) => (
        <div key={key} className={SETTINGS_ROW}>
          <div>
            <h3 id={`cloud-${key}-label`} className={ROW_TITLE}>
              {title}
            </h3>
            <p id={`cloud-${key}-help`} className={ROW_DESC}>
              {description}
            </p>
          </div>
          <Switch
            aria-labelledby={`cloud-${key}-label`}
            aria-describedby={`cloud-${key}-help`}
            checked={settings[key]}
            onCheckedChange={(checked) => void update({ [key]: checked })}
          />
        </div>
      ))}
      <div className={SETTINGS_ROW}>
        <div>
          <h3 id="cloud-smoothing-label" className={ROW_TITLE}>
            Smoothing
          </h3>
          <p id="cloud-smoothing-help" className={ROW_DESC}>
            {canSmooth
              ? 'Hold a few frames back to even out stutter on a jittery network, at the cost of a little delay. Applies right away.'
              : 'This version of macOS cannot set a stream buffer, so smoothing is unavailable.'}
          </p>
        </div>
        <select
          aria-labelledby="cloud-smoothing-label"
          aria-describedby="cloud-smoothing-help"
          value={canSmooth ? settings.smoothing : 'lowLatency'}
          disabled={!canSmooth}
          onChange={(event) =>
            void update({ smoothing: event.target.value as StreamSmoothing })
          }
          className={SELECT}
        >
          {SMOOTHING.map(({ value, label }) => (
            <option key={value} value={value}>
              {label}
            </option>
          ))}
        </select>
      </div>
      <div className={SETTINGS_ROW}>
        <div>
          <h3 id="cloud-fit-label" className={ROW_TITLE}>
            Picture
          </h3>
          <p id="cloud-fit-help" className={ROW_DESC}>
            Fit shows the whole picture; Fill covers the screen and crops the edges.
          </p>
        </div>
        <select
          aria-labelledby="cloud-fit-label"
          aria-describedby="cloud-fit-help"
          value={settings.videoFit}
          onChange={(event) =>
            void update({
              videoFit: event.target.value as CloudStreamSettings['videoFit'],
            })
          }
          className={SELECT}
        >
          <option value="fit">Fit</option>
          <option value="fill">Fill</option>
        </select>
      </div>
      <p className="m-0 text-[13px] text-orbit-muted">
        Smoothest on Ethernet or 5 GHz Wi-Fi, with the display at 60 or 120 Hz.
      </p>
      {error && (
        <p role="alert" className="m-0 text-sm text-rose-300">
          {error}
        </p>
      )}
    </div>
  )
}
