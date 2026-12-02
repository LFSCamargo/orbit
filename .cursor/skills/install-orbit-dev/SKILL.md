---
name: install-orbit-dev
description: Build Orbit from the current workspace in dev mode and install it locally as /Applications/Orbit Dev.app. Use for requests to build and install or reinstall the separate dev app on this Mac.
---

# Install Orbit Dev

Run from the Orbit repository root on macOS. Use the repo's dev installer so the build gets dev icons, its separate bundle identifier, and disabled self-updates.

1. Check whether the installed Orbit Dev is running. The installer refuses to replace a running bundle. If it is running, preserve its session and have it quit normally before reinstalling.
2. For the default Applications destination, run `env -u ORBIT_DEV_INSTALL_DIR bun run install:macos:dev`. Pass `ORBIT_DEV_INSTALL_DIR` only if the user requests a different destination. Wait for the installer to finish. It runs the library linkage check before copying the bundle.
3. Verify the installed copy. Set `dev_bundle` to the actual installed path when using a custom destination.

   ```bash
   dev_bundle="/Applications/Orbit Dev.app"
   /usr/libexec/PlistBuddy -c 'Print :CFBundleIdentifier' "$dev_bundle/Contents/Info.plist"
   /usr/libexec/PlistBuddy -c 'Print :CFBundleShortVersionString' "$dev_bundle/Contents/Info.plist"
   file "$dev_bundle/Contents/MacOS/Orbit"
   codesign --verify --deep --strict "$dev_bundle"
   ```

   Expect identifier `com.orbit.launcher.dev`. Report the installed path and version once verification succeeds.

Keep the production app and the shared library at `~/Library/Application Support/Orbit/` intact.
