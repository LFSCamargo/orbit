import { test } from 'node:test'
import assert from 'node:assert/strict'
import { releaseBundle } from '../lib/bundle.mjs'

const config = { productName: 'Orbit', mainBinaryName: 'Orbit', version: '2.6.2' }

test('picks the production app even when Orbit Dev.app sits next to it', () => {
  // Regression: install:macos:dev leaves Orbit Dev.app in the same bundle
  // folder, and release:macos took the first .app it found.
  const bundle = releaseBundle({
    config,
    macos: ['Orbit Dev.app', 'Orbit.app', 'Orbit.app.tar.gz', 'Orbit.app.tar.gz.sig'],
    dmg: [],
  })
  assert.equal(bundle.app, 'Orbit.app')
  assert.equal(bundle.binary, 'Orbit')
  assert.equal(bundle.updater, 'Orbit.app.tar.gz')
})

test('finds no app when only a dev build is there', () => {
  assert.equal(releaseBundle({ config, macos: ['Orbit Dev.app'], dmg: [] }).app, null)
})

test("takes only this version's production DMG", () => {
  const bundle = releaseBundle({
    config,
    macos: ['Orbit.app'],
    dmg: [
      'Orbit Dev_2.6.2_aarch64.dmg',
      'Orbit_2.6.1_aarch64.dmg',
      'Orbit_2.6.2_aarch64.dmg',
      'bundle_dmg.sh',
    ],
  })
  assert.equal(bundle.dmg, 'Orbit_2.6.2_aarch64.dmg')
  assert.equal(
    releaseBundle({ config, macos: [], dmg: ['Orbit_2.6.1_x64.dmg'] }).dmg,
    null,
  )
})

test('the binary falls back to the product name', () => {
  const bundle = releaseBundle({
    config: { productName: 'Orbit', version: '1.0.0' },
    macos: ['Orbit.app'],
    dmg: [],
  })
  assert.equal(bundle.binary, 'Orbit')
})

test('refuses a config without a product name or version', () => {
  assert.throws(() => releaseBundle({ config: { version: '1.0.0' }, macos: [], dmg: [] }))
  assert.throws(() =>
    releaseBundle({ config: { productName: 'Orbit' }, macos: [], dmg: [] }),
  )
})
