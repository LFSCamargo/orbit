#!/usr/bin/env node
/**
 * Prints the production build's files for scripts/release/release-macos.sh, one
 * `key=value` per line (app, binary, updater, dmg; empty when missing).
 * Usage: node scripts/release/release-bundle.mjs <bundle-dir> <tauri.conf.json>
 */
import { existsSync, readdirSync, readFileSync } from 'node:fs'
import { join } from 'node:path'
import { releaseBundle } from './lib/bundle.mjs'

const [bundleDir, configPath] = process.argv.slice(2)
if (!bundleDir || !configPath) {
  console.error(
    'Usage: node scripts/release/release-bundle.mjs <bundle-dir> <tauri.conf.json>',
  )
  process.exit(1)
}
const list = (dir) => (existsSync(dir) ? readdirSync(dir) : [])
try {
  const bundle = releaseBundle({
    config: JSON.parse(readFileSync(configPath, 'utf8')),
    macos: list(join(bundleDir, 'macos')),
    dmg: list(join(bundleDir, 'dmg')),
  })
  for (const [key, value] of Object.entries(bundle)) console.log(`${key}=${value ?? ''}`)
} catch (error) {
  console.error(`error: ${error.message}`)
  process.exit(1)
}
