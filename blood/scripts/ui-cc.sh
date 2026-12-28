#!/bin/sh
# Compiler wrapper for Shiv's Blood `pkg/ui` + `shiv_platform` native Linux host.
#
# Blood clears CPATH/C_INCLUDE_PATH and invokes the C compiler with a sanitized
# environment. Replay host dev-shell flags, expand `@response-file` arguments,
# and locate FreeType + HarfBuzz + libarchive + zlib + libdbus-1.
# EGL/GLES3/wayland-egl are loaded dynamically via dlopen at runtime (zero link deps).
set -eu
cc="${BLOOD_HOST_CC:-clang}"

flags="${NIX_CFLAGS_COMPILE:-} -DUI_LINUX_HAS_GLES=1"
libs="-larchive -lz -ldbus-1"

if [ -z "${NIX_BUILD_TOP:-}" ]; then
    for dir in /nix/store/*-libxcb-*-dev/include; do
        [ -f "$dir/xcb/xcb.h" ] && flags="$flags -isystem $dir" && break
    done
    for dir in /nix/store/*-harfbuzz-*-dev/include/harfbuzz; do
        [ -f "$dir/hb.h" ] && flags="$flags -isystem $dir" && break
    done
    for dir in /nix/store/*-harfbuzz-*/lib; do
        if [ -f "$dir/libharfbuzz.so" ] && file -L "$dir/libharfbuzz.so" | grep -q "64-bit"; then
            libs="$libs -L$dir -Wl,-rpath,$dir"
            break
        fi
    done
    for dir in /nix/store/*-libxcb-1.*/lib; do
        if [ -f "$dir/libxcb.so" ] && [ -f "$dir/libxcb-randr.so" ] \
            && file -L "$dir/libxcb.so" | grep -q "64-bit"; then
            libs="$libs -L$dir"
            break
        fi
    done
fi

if command -v pkg-config >/dev/null 2>&1; then
    for pkg in wayland-client xkbcommon fontconfig freetype2 harfbuzz xcb xcb-randr libarchive zlib dbus-1; do
        add=$(pkg-config --cflags --libs "$pkg" 2>/dev/null) && flags="$flags $add"
    done
fi

# shellcheck disable=SC2046
set -- $flags $libs $(for arg in "$@"; do
    case "$arg" in
        @*) cat "${arg#@}" ;;
        *) printf '%s\n' "$arg" ;;
    esac
done)
exec "$cc" "$@"
