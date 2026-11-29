/**
 * The production files of a Tauri macOS build, by name from tauri.conf.json.
 * The bundle folders also hold other builds' leftovers (Orbit Dev.app from
 * install:macos:dev, DMGs of older versions), so nothing is picked by
 * "the first .app". O(entries).
 */
export function releaseBundle({ config, macos, dmg }) {
  const product = config?.productName
  const version = config?.version
  if (!product || !version)
    throw new Error('tauri.conf.json needs productName and version')
  const app = `${product}.app`
  const dmgPrefix = `${product}_${version}_`
  return {
    app: macos.includes(app) ? app : null,
    binary: config.mainBinaryName ?? product,
    updater: `${app}.tar.gz`,
    dmg: dmg.find((name) => name.startsWith(dmgPrefix) && name.endsWith('.dmg')) ?? null,
  }
}
