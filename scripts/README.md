# Scripts

Repo tooling, one folder per purpose. Each folder keeps what its scripts need
beside them: shared code in `lib/`, tests in `__tests__/` (with their
`fixtures/`). Run everything from the repo root through `bun run <script>`;
`bun run test:scripts` runs every script test (`node --test scripts/`).

| Folder        | Purpose                                                             | Scripts (`bun run …`)                                                                                                                                                                                                        |
| ------------- | ------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `release/`    | Build, sign, check and publish Orbit for macOS                      | `release-macos.sh` (`release:macos`), `install-macos-dev.sh` (`install:macos:dev`), `release-bundle.mjs` (picks the production bundle), `check-linkage.mjs` (no non-macOS libraries), `updater-manifest.mjs` (`latest.json`) |
| `versioning/` | Bump the version, CHANGELOG and GitHub release notes                | `monopipeline.mjs` (`monopipeline`), `sync-version.mjs`                                                                                                                                                                      |
| `themes/`     | Bundled theme artwork                                               | `bundle-theme-artwork.mjs` (`bundle:themes`), `optimize-theme-artwork.mjs` (`optimize:themes`)                                                                                                                               |
| `runtimes/`   | Windows runtimes Orbit builds or checks                             | `wine/` (Orbit Wine build, packaging, patches; see its README), `fetch-gptk.sh`                                                                                                                                              |
| `security/`   | Secret scan, static analysis and dependency audits                  | `security-scan.sh` (`security`, `security:*`, pre-commit)                                                                                                                                                                    |
| `agents/`     | Keep agent skills identical across Cursor, Claude Code and OpenCode | `sync-agent-skills.sh` (`sync:skills`, `check:skills`)                                                                                                                                                                       |
| `cleanup/`    | Reclaim disk used by Orbit development                              | `cleanup-dev-storage.mjs` (`clean:report`, `clean`, `clean:deep`)                                                                                                                                                            |

A new script goes in the folder of its purpose (or a new one), with its
helpers and tests next to it. Scripts find the repo root from their own path
(`../..` from a folder here), so they work from any directory.
