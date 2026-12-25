#!/bin/sh
# Builds the CAD engine (bindings/wasm) to WebAssembly into public/engine, where the
# editor loads it from its own package. Needs wasm-pack.
set -eu
web="$(cd "$(dirname "$0")/.." && pwd)"
repo="$(cd "$web/.." && pwd)"
if toolchain="$(rustc --print sysroot 2>/dev/null)" && [ -d "$toolchain/lib" ]; then
  export DYLD_FALLBACK_LIBRARY_PATH="$toolchain/lib${DYLD_FALLBACK_LIBRARY_PATH:+:$DYLD_FALLBACK_LIBRARY_PATH}"
fi
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$repo/target}"
cd "$repo"
wasm-pack build bindings/wasm --target web --release --no-typescript --out-dir "$web/public/engine"
rm -f "$web/public/engine/.gitignore" "$web/public/engine/package.json"
# The editor's lazy fonts (web/src/engine.ts), from the kition-fonts checkout next to the
# repository (or KITION_FONTS_DIR); never committed here. Each folder is copied whole, the font
# with its licence beside it.
kition_fonts="${KITION_FONTS_DIR:-$repo/../kition-fonts}"
rm -rf "$web/public/fonts"
for family in droid-sans-fallback nanum-gothic; do
  if [ -d "$kition_fonts/fonts/$family" ]; then
    mkdir -p "$web/public/fonts"
    cp -R "$kition_fonts/fonts/$family" "$web/public/fonts/"
  else
    echo "warning: no $family in $kition_fonts; the editor draws Chinese or Korean text as boxes" >&2
  fi
done
