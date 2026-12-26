#!/usr/bin/env bash
# Clean wrapper to build/verify/render shiv_promo.blood via ../bloodshot while keeping
# /home/luxus/projects/bloodshot 100% git-clean at all times (trap ... EXIT cleanup).
set -euo pipefail

SHIV_ROOT="/home/luxus/projects/shiv"
BS_ROOT="/home/luxus/projects/bloodshot"
PROMO_SRC="$SHIV_ROOT/shiv_film/bloodshot/shiv_promo.blood"
TMP_DIR="$SHIV_ROOT/shiv_film/bloodshot/tmp"
STAGED_SRC="$BS_ROOT/src/examples/flagship/shiv_promo.blood"
CACHED_BIN="$TMP_DIR/shiv_promo"
BLOOD_UI_DEV="/nix/store/4ymw0a4nflbgh0vfc8x5bri5h8i0n6ni-blood-ui-29.0.1.1-dev"
BLOOD_UI_LIB="/nix/store/jnqhnks5wxci5ghw7gwgani1g7wbm98b-blood-ui-29.0.1.1"

mkdir -p "$TMP_DIR"

cleanup() {
  rm -f "$STAGED_SRC"
}
trap cleanup EXIT

mode="${1:-build}"
shift || true

run_in_env() {
  nix-shell -p clang lld pkg-config shaderc \
    ffmpeg.dev ffmpeg \
    wayland.dev wayland \
    libxkbcommon.dev libxkbcommon \
    libxcb.dev libxcb \
    fontconfig.dev fontconfig \
    harfbuzz.dev harfbuzz \
    freetype.dev freetype \
    fribidi.dev fribidi \
    icu.dev icu \
    libGLU.dev libGLU \
    cairo.dev cairo \
    libpng.dev libpng \
    libexif \
    zlib.dev zlib \
    vulkan-loader \
    --run "$1"
}

ENV_SETUP='
set -euo pipefail
INCS="$(pkg-config --cflags-only-I libavformat libavcodec libavutil libswscale cairo fribidi libexif glu harfbuzz fontconfig freetype2 libpng zlib wayland-client xkbcommon xcb xcb-randr | tr " " "\n" | sed -n "s/^-I//p" | sort -u | paste -sd:)"
LIBS="$(pkg-config --libs-only-L libavformat libavcodec libavutil libswscale cairo fribidi libexif glu harfbuzz fontconfig freetype2 libpng zlib wayland-client xkbcommon xcb xcb-randr | tr " " "\n" | sed -n "s/^-L//p" | sort -u | paste -sd:)"
export CPATH="'"$BLOOD_UI_DEV"'/include:${INCS}${CPATH:+:$CPATH}"
export LIBRARY_PATH="'"$BLOOD_UI_LIB"'/lib:${LIBS}${LIBRARY_PATH:+:$LIBRARY_PATH}"
export LD_LIBRARY_PATH="/run/opengl-driver/lib:'"$BLOOD_UI_LIB"'/lib:${LIBS}${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
export FONTCONFIG_FILE="'"$BS_ROOT"'/scripts/fonts-linux.conf"
REAL_CLANG="$(command -v clang)"
cat > "'"$TMP_DIR"'/blood-cc.sh" <<CCEOF
#!/usr/bin/env bash
export PATH="$PATH"
export CPATH="$CPATH"
export LIBRARY_PATH="$LIBRARY_PATH"
export NIX_CFLAGS_COMPILE="${NIX_CFLAGS_COMPILE:-}"
export NIX_LDFLAGS="${NIX_LDFLAGS:-}"
exec "$REAL_CLANG" "\$@"
CCEOF
chmod +x "'"$TMP_DIR"'/blood-cc.sh"
export BLOOD_CC="'"$TMP_DIR"'/blood-cc.sh"
'

case "$mode" in
  build)
    cp "$PROMO_SRC" "$STAGED_SRC"
    run_in_env "$ENV_SETUP
      \"$BS_ROOT/scripts/bloodshot\" build shiv_promo
      cp -f \"$BS_ROOT/target/shiv_promo\" \"$CACHED_BIN\"
      chmod +x \"$CACHED_BIN\"
    "
    rm -f "$STAGED_SRC"
    ;;
  verify)
    cp "$PROMO_SRC" "$STAGED_SRC"
    run_in_env "$ENV_SETUP
      \"$BS_ROOT/scripts/bloodshot\" verify shiv_promo $*
      cp -f \"$BS_ROOT/target/shiv_promo\" \"$CACHED_BIN\"
      chmod +x \"$CACHED_BIN\"
    "
    rm -f "$STAGED_SRC"
    ;;
  run)
    # Run the cached binary directly without touching ../bloodshot/src/
    ARGS_Q=""
    for a in "$@"; do
      ARGS_Q+=" $(printf '%q' "$a")"
    done
    run_in_env "$ENV_SETUP
      cd \"$BS_ROOT\"
      \"$CACHED_BIN\"$ARGS_Q
    "
    ;;
  qa)
    ARGS_Q=""
    for a in "$@"; do
      ARGS_Q+=" $(printf '%q' "$a")"
    done
    run_in_env "$ENV_SETUP
      \"$BS_ROOT/scripts/bloodshot\" qa$ARGS_Q
    "
    ;;
  sheet)
    ARGS_Q=""
    for a in "$@"; do
      ARGS_Q+=" $(printf '%q' "$a")"
    done
    run_in_env "$ENV_SETUP
      \"$BS_ROOT/scripts/bloodshot\" sheet$ARGS_Q
    "
    ;;
  *)
    echo "usage: $0 {build|verify|run|qa|sheet} [args...]" >&2
    exit 2
    ;;
esac

if [[ -n "$(git -C "$BS_ROOT" status --short)" ]]; then
  echo "ERROR: $BS_ROOT is not git-clean!" >&2
  git -C "$BS_ROOT" status --short >&2
  exit 1
fi
