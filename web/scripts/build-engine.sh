#!/bin/sh
# Builds the CAD engine (bindings/wasm) to WebAssembly into public/engine, where the
# editor loads it from its own package, and copies the fonts it draws with. Needs wasm-pack.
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
# The fonts for the characters a text's own font lacks: Inter, Droid Sans Fallback for Chinese and
# Japanese, Nanum Gothic for Korean, from the kition-fonts checkout next to the repository (or
# KITION_FONTS_DIR). The engine names the files a drawing's text needs and the editor reads those
# (web/src/engine.ts).
fonts="${KITION_FONTS_DIR:-$repo/../kition-fonts}/fonts"
rm -rf "$web/public/resources/fonts"
if [ -f "$fonts/inter/Inter-Variable.ttf" ] && [ -f "$fonts/droid-sans-fallback/DroidSansFallbackFull.ttf" ]; then
  mkdir -p "$web/public/resources/fonts"
  cp "$fonts/inter/Inter-Variable.ttf" "$web/public/resources/fonts/"
  cp "$fonts/inter/OFL.txt" "$web/public/resources/fonts/Inter-OFL.txt"
  cp "$fonts/droid-sans-fallback/DroidSansFallbackFull.ttf" "$web/public/resources/fonts/"
  cp "$fonts/droid-sans-fallback/NOTICE" "$web/public/resources/fonts/DroidSansFallback-NOTICE.txt"
  cp "$fonts/nanum-gothic/NanumGothic-Regular.ttf" "$web/public/resources/fonts/"
  cp "$fonts/nanum-gothic/OFL.txt" "$web/public/resources/fonts/NanumGothic-OFL.txt"
else
  echo "warning: no kition-fonts checkout at $fonts; Chinese, Japanese and Korean show as boxes" >&2
fi
