---
name: install-orbit-prod
description: Build Orbit from the current workspace in production mode and install it locally as /Applications/Orbit.app. Use for requests to build and install or reinstall the production app on this Mac.
---

# Install Orbit production build

Run from the Orbit repository root on macOS. This workflow installs the current working tree using the production Tauri configuration. Distribution artifacts and publishing belong to the release workflow.

1. Check whether the installed `/Applications/Orbit.app` is running with `pgrep -fl '^/Applications/Orbit\.app/Contents/MacOS/'`. If it is running, preserve its session and have it quit normally before replacing the bundle.
2. Build the production app only. The configuration override avoids generating an updater archive or needing an updater signing key for a local install.

   ```bash
   case "$(uname -m)" in
     arm64) orbit_target=aarch64-apple-darwin ;;
     x86_64) orbit_target=x86_64-apple-darwin ;;
     *) echo "Unsupported Mac architecture" >&2; exit 1 ;;
   esac
   env -u ORBIT_DEV_MODE CI=true bun run --cwd apps/desktop tauri build \
     --target "$orbit_target" --bundles app \
     --config '{"bundle":{"createUpdaterArtifacts":false}}'
   ```

3. Find the result at `apps/desktop/src-tauri/target/<target>/release/bundle/macos/Orbit.app`. Verify that its `CFBundleIdentifier` is `com.orbit.launcher`, run `codesign --verify --deep --strict` on it, and run `node scripts/release/check-linkage.mjs <bundle>/Contents/MacOS/Orbit`. Proceed only after these checks pass.
4. Create a unique staging directory beside the install destination with `mktemp -d /Applications/.orbit-install.XXXXXX`. Use `ditto` to copy the verified bundle to `Orbit.app` within staging and verify the copy's signature. Recheck that the installed app has quit. Move any existing `/Applications/Orbit.app` into staging as `previous.app`, then move the staged `Orbit.app` into Applications. If the move or installed verification fails, restore the previous bundle.
5. Verify the installed bundle's signature, identifier, version, and architecture. Remove the staging directory after success. Report the installed path and version. The standard production configuration uses a local ad-hoc signature.

Keep both Orbit Dev and the shared library at `~/Library/Application Support/Orbit/` intact. Check the installed copy before reporting success.
