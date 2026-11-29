import { clsx } from 'clsx'
import { Focusable } from '@/components/focus/Focusable'
import { SkeletonBlock } from '@/components/feedback/Skeleton'
import { useAppIcon } from '@/hooks/useAppIcon'
import { appIconPreview } from '@/lib/appIcons'

const GRID = 'grid grid-cols-[repeat(auto-fill,minmax(6.5rem,1fr))] gap-3'

/** Settings → General → App icon: the Dock and Finder icon. */
export function AppIconSettings() {
  const { state, error, select } = useAppIcon()

  return (
    <div className="space-y-4">
      <p className="text-sm text-orbit-muted">
        {state?.devMode
          ? 'This is a dev build, so every icon wears a DEV MODE ribbon and it never looks like your installed Orbit.'
          : 'Shown in the Dock and in Finder, and kept after Orbit quits.'}
      </p>
      {state ? (
        <div role="radiogroup" aria-label="App icon" className={GRID}>
          {state.icons.map((icon, index) => {
            const active = icon.id === state.selected
            return (
              <Focusable
                key={icon.id}
                focusId={`settings-app-icon-${icon.id}`}
                group="settings-app-icons"
                order={index}
                noScale
                noRing
                role="radio"
                aria-checked={active}
                aria-label={icon.name}
                onClick={() => void select(icon.id)}
                className={clsx(
                  'orbit-glass-control orbit-transition flex flex-col items-center gap-2 rounded-card px-2 pb-3 pt-3.5 ring-1',
                  active ? 'ring-2 ring-orbit-accent' : 'ring-white/10',
                )}
              >
                <img
                  src={appIconPreview(icon.id, state.devMode)}
                  alt=""
                  className="size-16"
                  draggable={false}
                />
                <span className="text-xs font-medium">{icon.name}</span>
              </Focusable>
            )
          })}
        </div>
      ) : (
        <div role="status" aria-label="Loading app icons" className={GRID}>
          {[0, 1, 2, 3, 4].map((index) => (
            <SkeletonBlock key={index} className="aspect-square rounded-card" />
          ))}
        </div>
      )}
      {error && (
        <p role="alert" className="text-sm text-rose-300">
          {error}
        </p>
      )}
    </div>
  )
}
