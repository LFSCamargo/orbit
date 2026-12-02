import { useId } from 'react'
import { OptionSelect } from '@/components/ui/option-select'
import { useQuery } from '@tanstack/react-query'
import { getComponentStatus } from '@/lib/tauri'
import type { CompatibilityOverrides, GameDisplay } from '@/types/runtime'

const field =
  'mt-2 min-h-12 w-full rounded-card border border-orbit-border bg-orbit-surface px-3 py-2.5 text-sm text-orbit-foreground'

export function CompatibilityOverridesEditor({
  value,
  onChange,
  gameControlsResolution,
}: {
  gameControlsResolution: boolean
  value: CompatibilityOverrides
  onChange: (value: CompatibilityOverrides) => void
}) {
  const { data: installed } = useQuery({
    queryKey: ['component-status'],
    queryFn: getComponentStatus,
  })
  const hasDxvk = installed?.some((component) => component.id === 'dxvk') ?? false
  const hasDxmt = installed?.some((component) => component.id === 'dxmt') ?? false
  const hasGptk = installed?.some((component) => component.id === 'gptk') ?? false
  const hasMoltenVk = installed?.some((component) => component.id === 'moltenvk') ?? false
  const frameRateReady = hasGptk || hasDxmt || (hasDxvk && hasMoltenVk)
  const dxmtActive =
    value.graphics === 'dxmt' || (value.graphics === 'auto' && !hasGptk && hasDxmt)
  const d3dmetalActive =
    value.graphics === 'd3dmetal' || (value.graphics === 'auto' && hasGptk)
  const canEditDxmt = value.graphics === undefined || dxmtActive
  const patch = (next: CompatibilityOverrides) => onChange({ ...value, ...next })
  return (
    <div className="space-y-4 rounded-card bg-white/[0.03] p-4">
      <div>
        <h3 className="font-medium">Game-specific compatibility</h3>
        <p className="mt-1 text-xs text-orbit-muted">
          {gameControlsResolution
            ? 'Counter-Strike 2 uses its own in-game resolution settings.'
            : 'Fit monitor detects 16:10, 16:9, and ultrawide displays. On displays without a matching mode, choose a fullscreen resolution in the game.'}
        </p>
      </div>
      <div className="grid gap-4 md:grid-cols-2">
        <label className="text-sm text-orbit-muted">
          Display mode
          <OptionSelect
            aria-label="Game display mode"
            className={field}
            value={gameControlsResolution ? 'inGame' : (value.gameDisplay ?? 'inherit')}
            onValueChange={(mode) => patch({ gameDisplay: mode as GameDisplay })}
            disabled={gameControlsResolution}
          >
            <option value="inherit">Use global default</option>
            <option value="inGame">Choose in game</option>
            <option value="fit1080p">Fit monitor · 1080p</option>
            <option value="fit900p">Fit monitor · 900p</option>
            <option value="fit720p">Fit monitor · 720p</option>
          </OptionSelect>
        </label>
        <label className="text-sm text-orbit-muted">
          Graphics
          <OptionSelect
            aria-label="Game graphics override"
            className={field}
            value={value.graphics ?? ''}
            onValueChange={(selectedValue) =>
              patch({
                graphics: (selectedValue ||
                  undefined) as CompatibilityOverrides['graphics'],
              })
            }
          >
            <option value="">Use global default</option>
            <option value="auto">Automatic</option>
            <option value="wine">Wine</option>
            <option value="dxvk" disabled={!hasDxvk || !hasMoltenVk}>
              DXVK{!hasDxvk || !hasMoltenVk ? ' (component required)' : ''}
            </option>
            <option value="dxmt" disabled={!hasDxmt}>
              DXMT{!hasDxmt ? ' (component required)' : ''}
            </option>
            <option value="d3dmetal" disabled={!hasGptk}>
              D3DMetal{!hasGptk ? ' (Apple package required)' : ''}
            </option>
          </OptionSelect>
        </label>
        <label className="text-sm text-orbit-muted">
          Synchronization
          <OptionSelect
            aria-label="Game synchronization override"
            className={field}
            value={value.synchronization ?? ''}
            onValueChange={(selectedValue) =>
              patch({
                synchronization: (selectedValue ||
                  undefined) as CompatibilityOverrides['synchronization'],
              })
            }
          >
            <option value="">Use global default</option>
            <option value="default">Default</option>
            <option value="esync">ESync</option>
            <option value="msync">MSync</option>
          </OptionSelect>
        </label>
        <label className="text-sm text-orbit-muted">
          Frame rate limit
          <input
            aria-label="Game frame rate limit override"
            className={field}
            type="number"
            min={1}
            max={1000}
            placeholder={frameRateReady ? 'Unlimited' : 'Install GPTK, DXMT, or DXVK'}
            disabled={!frameRateReady}
            value={value.frameRateLimit ?? ''}
            onChange={(e) => {
              const frameRateLimit = e.target.value ? Number(e.target.value) : undefined
              const needsEngine =
                frameRateLimit != null &&
                value.graphics !== 'd3dmetal' &&
                value.graphics !== 'dxvk' &&
                value.graphics !== 'dxmt'
              patch({
                frameRateLimit,
                graphics: needsEngine
                  ? hasGptk
                    ? 'd3dmetal'
                    : hasDxmt
                      ? 'dxmt'
                      : 'dxvk'
                  : value.graphics,
              })
            }}
          />
        </label>
      </div>
      <div className="grid gap-4 md:grid-cols-2">
        <BooleanOverride
          label="Metal performance HUD"
          value={value.metalHud}
          onChange={(metalHud) => patch({ metalHud })}
        />
        <BooleanOverride
          label="AVX instructions"
          value={value.avx}
          onChange={(avx) => patch({ avx })}
        />
        <BooleanOverride
          label="D3DMetal DLSS support"
          description={
            hasGptk
              ? 'Set this to On and relaunch. On supported titles, enable DLSS Frame Generation and VSync in the game.'
              : 'Install the Apple Game Porting Toolkit to use D3DMetal DLSS support.'
          }
          disabled={!hasGptk}
          value={value.graphics === undefined || d3dmetalActive ? value.upscaling : false}
          onChange={(upscaling) =>
            patch(
              upscaling === undefined
                ? { upscaling }
                : { upscaling, graphics: 'd3dmetal', dxmtNvidiaExtensions: false },
            )
          }
        />
        <BooleanOverride
          label="DXMT spatial upscaling"
          disabled={!hasDxmt || !canEditDxmt}
          value={canEditDxmt ? value.upscaling : false}
          onChange={(upscaling) => {
            if (canEditDxmt) patch({ upscaling, graphics: 'dxmt' })
          }}
        />
        <BooleanOverride
          label="DXMT NVIDIA extensions"
          disabled={!hasDxmt || !canEditDxmt}
          value={value.dxmtNvidiaExtensions}
          onChange={(dxmtNvidiaExtensions) => {
            if (canEditDxmt) patch({ dxmtNvidiaExtensions, graphics: 'dxmt' })
          }}
        />
      </div>
    </div>
  )
}

function BooleanOverride({
  label,
  description,
  value,
  onChange,
  disabled = false,
}: {
  label: string
  description?: string
  value?: boolean
  disabled?: boolean
  onChange: (value?: boolean) => void
}) {
  const descriptionId = useId()
  return (
    <label className="text-sm text-orbit-muted">
      {label}
      <OptionSelect
        aria-label={`${label} override`}
        aria-describedby={description ? descriptionId : undefined}
        className={field}
        disabled={disabled}
        value={value === undefined ? '' : value ? 'on' : 'off'}
        onValueChange={(selectedValue) =>
          onChange(selectedValue === '' ? undefined : selectedValue === 'on')
        }
      >
        <option value="">Use global default</option>
        <option value="on">On</option>
        <option value="off">Off</option>
      </OptionSelect>
      {description && (
        <span id={descriptionId} className="mt-2 block text-xs">
          {description}
        </span>
      )}
    </label>
  )
}
