import { test } from 'node:test'
import assert from 'node:assert/strict'
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { bumpSemver, changelogEntry, insertChangelogEntry } from '../lib/release.mjs'

test('bumpSemver accepts valid semver and rejects invalid prerelease characters', () => {
  assert.equal(bumpSemver('1.2.3', 'patch'), '1.2.4')
  assert.equal(bumpSemver('1.2.3-rc.1', 'patch'), '1.2.4')
  assert.equal(bumpSemver('1.2.3', '2.0.0-alpha.1'), '2.0.0-alpha.1')
  assert.throws(() => bumpSemver('1.2.3', '2.0.0-bad_pre'), /Unknown bump kind/)
  assert.throws(() => bumpSemver('1.2.3', '2.0.0-bad+build'), /Unknown bump kind/)
  assert.throws(() => bumpSemver('1.2.3-bad_pre', 'patch'), /Invalid semver/)
})

test('insertChangelogEntry inserts before an existing prerelease heading', () => {
  const dir = mkdtempSync(join(tmpdir(), 'orbit-changelog-test-'))
  try {
    const changelogPath = join(dir, 'CHANGELOG.md')
    writeFileSync(
      changelogPath,
      `# Changelog\n\nIntro paragraph.\n\n## [2.0.0-rc.1] - 2026-11-01\n\nPrerelease.\n`,
    )
    const entry = changelogEntry('2.0.0', '2026-11-10', 'Stable release')
    insertChangelogEntry(dir, entry, '2.0.0')

    const updated = readFileSync(changelogPath, 'utf8')
    const stableIdx = updated.indexOf('## [2.0.0] - 2026-11-10')
    const prereleaseIdx = updated.indexOf('## [2.0.0-rc.1] - 2026-11-01')
    assert.ok(stableIdx > 0, 'expected new entry to be inserted')
    assert.ok(prereleaseIdx > stableIdx, 'expected new entry before prerelease heading')
  } finally {
    rmSync(dir, { recursive: true, force: true })
  }
})
