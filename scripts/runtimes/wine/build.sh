#!/usr/bin/env bash
# Build Orbit Wine (CrossOver sources: MSync + D3DMetal hooks) for x86_64 macOS
# and install it as an Orbit compatibility component. Runs on Apple Silicon
# through Rosetta. Needs: Xcode CLT, Homebrew mingw-w64, bison, freetype,
# gnutls (headers only), and an existing Gcenx Wine for its x86_64 libraries
# (including libSDL2, which winebus uses to pass controllers to games).
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../../.." && pwd)"
SOURCES="$ROOT/scripts/runtimes/wine/sources.json"
# The Orbit Wine version (CrossOver version plus Orbit's rebuild number)
# names the component folder; the CrossOver version names the source tarball.
{
  IFS= read -r VERSION
  IFS= read -r CROSSOVER_VERSION
  IFS= read -r SHA256
  IFS= read -r URL
  IFS= read -r MONO_VERSION
  IFS= read -r MONO_URL
  IFS= read -r MONO_SHA256
  IFS= read -r GECKO_VERSION
  IFS= read -r SDL_VERSION
  IFS= read -r SDL_URL
  IFS= read -r SDL_SHA256
} < <(node -e '
  const s = JSON.parse(require("fs").readFileSync(process.argv[1], "utf8"))
  const values = [
    s.release.version,
    s.crossover.version,
    s.crossover.sha256,
    s.crossover.url,
    s.mono.version,
    s.mono.url,
    s.mono.sha256,
    s.gecko.version,
    s.sdl2.version,
    s.sdl2.url,
    s.sdl2.sha256,
  ]
  for (const v of values) {
    if (typeof v !== "string" || v.includes("\n")) process.exit(1)
    console.log(v)
  }
' "$SOURCES")

if [[ "$VERSION" != "$CROSSOVER_VERSION" && "$VERSION" != "$CROSSOVER_VERSION"-* ]]; then
  echo "release.version $VERSION is not a build of CrossOver $CROSSOVER_VERSION" >&2
  exit 2
fi
WORK="${ORBIT_WINE_WORK:-$HOME/work/orbit-wine-build}"
ORBIT="$HOME/Library/Application Support/Orbit"
DEST="${ORBIT_WINE_DEST:-$ORBIT/runtimes/components/orbit-wine/$VERSION}"
DEPS_FROM="${ORBIT_WINE_DEPS:-$ORBIT/steam-windows/wine-11.21/Wine Devel.app/Contents/Resources/wine/lib}"
BREW="$(brew --prefix)"

if [[ ! -d "$DEPS_FROM" ]]; then
  echo "x86_64 libraries not found at $DEPS_FROM (sign in to Steam in Orbit once, or set ORBIT_WINE_DEPS)" >&2
  exit 2
fi
if [[ ! -f "$DEPS_FROM/libSDL2-2.0.0.dylib" ]]; then
  echo "libSDL2-2.0.0.dylib not found in $DEPS_FROM; games would get no controllers" >&2
  exit 2
fi

fetch_verified() { # url sha256 dest
  local url="$1" sha="$2" dest="$3"
  if [[ ! -f "$dest" ]]; then
    curl -fL --proto '=https' --tlsv1.2 -o "$dest.part" "$url"
    if ! echo "$sha  $dest.part" | shasum -a 256 -c -; then
      rm -f "$dest.part"
      return 1
    fi
    mv "$dest.part" "$dest"
  else
    echo "$sha  $dest" | shasum -a 256 -c -
  fi
}

mkdir -p "$WORK/src" "$WORK/deps/include" "$WORK/deps/lib" "$WORK/build"
TARBALL="$WORK/crossover-sources-$CROSSOVER_VERSION.tar.gz"
fetch_verified "$URL" "$SHA256" "$TARBALL"
MONO_TARBALL="$WORK/wine-mono-$MONO_VERSION-x86.tar.xz"
fetch_verified "$MONO_URL" "$MONO_SHA256" "$MONO_TARBALL"
# SDL2 headers for winebus' SDL backend (controllers → XInput). Only the
# headers are used; the library is the Gcenx bundle's x86_64 build.
SDL_TARBALL="$WORK/SDL2-$SDL_VERSION.tar.gz"
fetch_verified "$SDL_URL" "$SDL_SHA256" "$SDL_TARBALL"
if [[ ! -d "$WORK/src/sources/wine" ]]; then
  tar -xzf "$TARBALL" -C "$WORK/src" sources/wine
fi
# Orbit patches on top of CrossOver (see patches/). Already-applied ones are skipped.
for patch_file in "$ROOT"/scripts/runtimes/wine/patches/*.patch; do
  if patch -d "$WORK/src/sources/wine" -p1 -R -s -f --dry-run < "$patch_file" >/dev/null 2>&1; then
    continue
  fi
  patch -d "$WORK/src/sources/wine" -p1 -s < "$patch_file"
done

# The bundled libraries have bare install names, so configure cannot derive
# the names Wine dlopens; they are pinned to the Gcenx bundle's below.
# Only these headers and x86_64 libraries are visible to configure, so arm64
# Homebrew libraries are never linked by accident.
cp -a "$DEPS_FROM"/*.dylib "$WORK/deps/lib/"
ln -sfn "$BREW/include/freetype2" "$WORK/deps/include/freetype2"
ln -sfn "$BREW/include/gnutls" "$WORK/deps/include/gnutls"
rm -rf "$WORK/deps/include/SDL2"
mkdir -p "$WORK/deps/include/SDL2"
tar -xzf "$SDL_TARBALL" -C "$WORK/deps/include/SDL2" --strip-components=2 "SDL2-$SDL_VERSION/include"

# Use development headers only from Homebrew. All linked media libraries and
# runtime plugins come from the x86_64 Wine distribution.
GST_HEADERS="${ORBIT_GSTREAMER_INCLUDE:-$BREW/opt/gstreamer/include/gstreamer-1.0}"
GST_FRAMEWORK="$DEPS_FROM/GStreamer.framework"
if [[ ! -f "$GST_HEADERS/gst/gst.h" || ! -f "$GST_FRAMEWORK/Libraries/libgstvideo-1.0.dylib" ]]; then
  echo "Missing GStreamer headers or bundled x86_64 framework; see scripts/runtimes/wine/README.md" >&2
  exit 2
fi
ln -sfn "$GST_FRAMEWORK/Libraries" "$WORK/deps/gst-lib"
TOOLS_PATH="$BREW/opt/bison/bin:$BREW/bin:/usr/bin:/bin:/usr/sbin:/sbin"
build_env=(/usr/bin/env -i HOME="$HOME" PATH="$TOOLS_PATH" MACOSX_DEPLOYMENT_TARGET=11.0)

cd "$WORK/build"
# Build tools such as sfnt2fon load freetype by its bare install name, and SIP
# strips DYLD_* from make, so dyld only finds it in the working directory.
ln -sfn "$WORK/deps/lib/libfreetype.dylib" libfreetype.dylib
# Reconfigure a tree from before SDL was enabled, so controllers are not lost.
if [[ ! -f Makefile ]] || grep -q '^FREETYPE_LIBS = -L/opt/homebrew' Makefile ||
  ! grep -q '^SDL2_LIBS = .*-lSDL2' Makefile || ! grep -q '^GSTREAMER_LIBS = .*-lgstreamer' Makefile; then
  arch -x86_64 "${build_env[@]}" \
    CC="clang -arch x86_64" CXX="clang++ -arch x86_64" \
    CPPFLAGS="-I$WORK/deps/include -I$WORK/deps/include/freetype2" \
    LDFLAGS="-L$WORK/deps/lib" PKG_CONFIG=false \
    FREETYPE_CFLAGS="-I$WORK/deps/include/freetype2" FREETYPE_LIBS="-L$WORK/deps/lib -lfreetype" \
    GSTREAMER_CFLAGS="-I$GST_HEADERS -I$BREW/opt/glib/include/glib-2.0 -I$BREW/opt/glib/lib/glib-2.0/include" \
    GSTREAMER_LIBS="-L$WORK/deps/gst-lib -lgstvideo-1.0 -lgstaudio-1.0 -lgstbase-1.0 -lgsttag-1.0 -lgstreamer-1.0 -lgobject-2.0 -lglib-2.0" \
    GNUTLS_CFLAGS="-I$WORK/deps/include" GNUTLS_LIBS="-L$WORK/deps/lib -lgnutls" \
    SDL2_CFLAGS="-I$WORK/deps/include/SDL2" SDL2_LIBS="-L$WORK/deps/lib -lSDL2" \
    ac_cv_lib_soname_freetype=libfreetype.6.dylib ac_cv_lib_soname_gnutls=libgnutls.30.dylib \
    ac_cv_lib_soname_SDL2=libSDL2-2.0.0.dylib \
    ac_cv_lib_soname_vulkan=libvulkan.1.dylib \
    ../src/sources/wine/configure --prefix="$WORK/install" \
    --enable-archs=i386,x86_64 --disable-tests --without-x \
    --without-alsa --without-capi --without-dbus --without-fontconfig \
    --without-gphoto --without-gssapi --without-krb5 --without-netapi \
    --without-oss --without-pulse --without-sane --without-udev --without-usb \
    --without-v4l2 --without-pcap --without-inotify --with-sdl \
    --with-gstreamer --with-gnutls --with-freetype --with-mingw \
    --with-vulkan --with-opencl --with-coreaudio
fi
if ! grep -q '^SDL2_LIBS = .*-lSDL2' Makefile; then
  echo "configure did not enable SDL; winebus would drop controllers" >&2
  exit 1
fi
arch -x86_64 "${build_env[@]}" make -j"$(sysctl -n hw.ncpu)"
rm -rf "$WORK/install"
arch -x86_64 "${build_env[@]}" make install

# Self-contained component: an app bundle that declares the games category, so
# macOS Game Mode boosts the game's Wine processes (patch 0002 starts every
# Wine process from Contents/MacOS/wine). Wine resolves lib/ and share/ as
# ../lib and ../share from its loader, so MacOS works like bin/.
APP="$DEST.part/Orbit Wine.app"
CONTENTS="$APP/Contents"
UNIX_DIR="$CONTENTS/lib/wine/x86_64-unix"
rm -rf "$DEST.part"
mkdir -p "$CONTENTS/MacOS"
cp -a "$WORK/install/lib" "$WORK/install/share" "$CONTENTS/"
cp -a "$WORK/deps/lib/." "$CONTENTS/lib/"
cp -a "$GST_FRAMEWORK" "$CONTENTS/lib/"
install_name_tool -add_rpath '@loader_path/../../GStreamer.framework/Libraries' "$UNIX_DIR/winegstreamer.so"
# SDL2 with Orbit's pad bridge, so pads Orbit reads natively reach games.
bash "$ROOT/scripts/runtimes/wine/build-sdl2.sh" --into "$CONTENTS/lib"
cp -p "$UNIX_DIR/wine" "$CONTENTS/MacOS/wine"
cp -p "$WORK/install/bin/wineserver" "$CONTENTS/MacOS/wineserver"
ln -s ../lib/wine/x86_64-unix/ntdll.so "$CONTENTS/MacOS/ntdll.so"
ln -s MacOS "$CONTENTS/bin"
sed "s/@VERSION@/$VERSION/" "$ROOT/scripts/runtimes/wine/Info.plist" > "$CONTENTS/Info.plist"
# Wine Mono and Gecko in share/wine, so a new or updated prefix never waits
# on an install prompt nobody can see.
mkdir -p "$CONTENTS/share/wine/mono" "$CONTENTS/share/wine/gecko"
tar -xJf "$MONO_TARBALL" -C "$CONTENTS/share/wine/mono"
cp -a "$DEPS_FROM/../share/wine/gecko/wine-gecko-$GECKO_VERSION-x86" \
  "$DEPS_FROM/../share/wine/gecko/wine-gecko-$GECKO_VERSION-x86_64" "$CONTENTS/share/wine/gecko/"
# The bundled libraries have bare install names; Wine's Unix modules find them
# in `lib/` through this rpath, as in the Gcenx bundle.
for module in "$UNIX_DIR"/*.so "$UNIX_DIR/wine" "$CONTENTS/MacOS/wine" "$CONTENTS/MacOS/wineserver"; do
  if ! otool -l "$module" | grep -q "path @loader_path/../../ "; then
    install_name_tool -add_rpath @loader_path/../../ "$module" 2>/dev/null || true
  fi
  # The bundle's main executable is signed with the bundle below.
  if [[ "$module" != "$CONTENTS/MacOS/wine" ]]; then
    codesign --force -s - "$module" 2>/dev/null
  fi
done
# The main executable's signature must bind this Info.plist.
codesign --force --sign - "$APP"
codesign --verify --strict "$APP"
# Exercise the packaged DLL, Unix bridge and plugins in a disposable prefix.
(
  media_test="$(mktemp -d)"
  trap 'rm -rf "$media_test"' EXIT
  cd "$media_test"
  x86_64-w64-mingw32-gcc "$ROOT/scripts/runtimes/wine/media-reader-test.c" -o read.exe -lmfplat -lmfreadwrite -lole32
  ffmpeg -nostdin -loglevel error -f lavfi -i color=size=64x64:duration=1 -c:v libx264 -pix_fmt yuv420p sample.mp4
  WINEPREFIX="$media_test/prefix" WINEDLLOVERRIDES='mscoree,mshtml=' WINEDEBUG=-all "$CONTENTS/MacOS/wine" read.exe
  WINEPREFIX="$media_test/prefix" "$CONTENTS/MacOS/wineserver" -w
)
rm -rf "$DEST"
mv "$DEST.part" "$DEST"
/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister \
  -f "$DEST/Orbit Wine.app"
echo "Installed Orbit Wine $VERSION at $DEST/Orbit Wine.app"
