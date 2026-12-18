#!/bin/sh
# Shiv one-line installer & updater for Linux, NixOS, and macOS (Experimental).
#
# Usage:
#   curl -fsSL https://baxter-society.github.io/shiv/install.sh | sh
#   curl -fsSL https://baxter-society.github.io/shiv/install.sh | sh -s -- [OPTIONS]
#
# Options:
#   --version <tag>   Install a specific release tag (e.g. v0.30.0)
#   --appimage        Force Linux AppImage install (even on NixOS)
#   --nix             Force Nix profile install
#   --dir <path>      Override CLI bin directory (default: ~/.local/bin)
#   --uninstall       Remove installed Shiv binary, wrapper, desktop entry, and icon
#   -h, --help        Show this help message

set -eu

REPO="baxter-society/shiv"
API_URL="${SHIV_INSTALL_API_URL:-https://api.github.com/repos/${REPO}/releases/latest}"
DOWNLOAD_BASE="${SHIV_INSTALL_BASE_URL:-https://github.com/${REPO}/releases/download}"
MINISIGN_PUBKEY="RWRBFL2rWnh5xRpO+dgNtgShd31XGeGD1EUEqnx4tnsTdjvNmWQvbrhN"

VERSION=""
FORCE_APPIMAGE=0
FORCE_NIX=0
UNINSTALL=0
BIN_DIR="${HOME}/.local/bin"
DATA_HOME="${XDG_DATA_HOME:-${HOME}/.local/share}"

usage() {
  cat <<'EOF'
Shiv installer & updater

USAGE:
  install.sh [OPTIONS]

OPTIONS:
  --version <tag>   Install a specific release tag (e.g. v0.30.0)
  --appimage        Force Linux AppImage install (even on NixOS)
  --nix             Force Nix profile install
  --dir <path>      Override CLI bin directory (default: ~/.local/bin)
  --uninstall       Remove installed Shiv binary, wrapper, desktop entry, and icon
  -h, --help        Show this help message
EOF
}

say() {
  printf '%s\n' "$*"
}

warn() {
  printf 'warning: %s\n' "$*" >&2
}

die() {
  printf 'error: %s\n' "$*" >&2
  exit 1
}

need_cmd() {
  command -v "$1" >/dev/null 2>&1 || die "required command not found: $1"
}

fetch_to() {
  _url="$1"
  _out="$2"
  if command -v curl >/dev/null 2>&1; then
    curl -fsSL --proto '=https' --tlsv1.2 -H "User-Agent: shiv-installer" -o "$_out" "$_url"
  elif command -v wget >/dev/null 2>&1; then
    wget -qO "$_out" --header="User-Agent: shiv-installer" "$_url"
  else
    die "either curl or wget is required"
  fi
}

fetch_text() {
  _url="$1"
  case "$_url" in
    https://*)
      if command -v curl >/dev/null 2>&1; then
        curl -fsSL --proto '=https' --tlsv1.2 -H "User-Agent: shiv-installer" "$_url"
      elif command -v wget >/dev/null 2>&1; then
        wget -qO- --header="User-Agent: shiv-installer" "$_url"
      else
        die "either curl or wget is required"
      fi
      ;;
    http://127.0.0.1:*|http://localhost:*)
      if command -v curl >/dev/null 2>&1; then
        curl -fsSL -H "User-Agent: shiv-installer" "$_url"
      elif command -v wget >/dev/null 2>&1; then
        wget -qO- --header="User-Agent: shiv-installer" "$_url"
      else
        die "either curl or wget is required"
      fi
      ;;
    *)
      die "refusing insecure metadata URL: $_url"
      ;;
  esac
}

# Local http:// mock servers in tests use SHIV_INSTALL_BASE_URL=http://127.0.0.1:...
fetch_asset() {
  _asset_url="$1"
  _asset_out="$2"
  case "$_asset_url" in
    https://*)
      fetch_to "$_asset_url" "$_asset_out"
      ;;
    http://127.0.0.1:*|http://localhost:*)
      if command -v curl >/dev/null 2>&1; then
        curl -fsSL -H "User-Agent: shiv-installer" -o "$_asset_out" "$_asset_url"
      else
        wget -qO "$_asset_out" --header="User-Agent: shiv-installer" "$_asset_url"
      fi
      ;;
    *)
      die "refusing insecure download URL: $_asset_url"
      ;;
  esac
}

verify_sha256() {
  _file="$1"
  _sha_file="$2"
  _expected="$(awk '{print $1; exit}' "$_sha_file")"
  if [ -z "$_expected" ]; then
    die "checksum file is empty: $_sha_file"
  fi
  if command -v sha256sum >/dev/null 2>&1; then
    _actual="$(sha256sum "$_file" | awk '{print $1}')"
  elif command -v shasum >/dev/null 2>&1; then
    _actual="$(shasum -a 256 "$_file" | awk '{print $1}')"
  else
    die "sha256sum or shasum is required to verify downloads"
  fi
  if [ "$_actual" != "$_expected" ]; then
    die "SHA-256 verification failed for $(basename "$_file") (expected $_expected, got $_actual)"
  fi
}

verify_minisig_if_available() {
  _sig_target="$1"
  _sig_url="$2"
  _sig_file="$3"
  if command -v minisign >/dev/null 2>&1; then
    fetch_asset "$_sig_url" "$_sig_file" \
      || die "minisign is installed but could not fetch signature $(basename "$_sig_file")"
    minisign -Vm "$_sig_target" -x "$_sig_file" -P "$MINISIGN_PUBKEY" >/dev/null 2>&1 \
      || die "minisign signature verification failed for $(basename "$_sig_target")"
    say "Verified minisign signature."
  fi
}

validate_tag() {
  tag="$1"
  case "$tag" in
    v[0-9]*)
      case "$tag" in
        */*|*..*|*" "*|*"	"*) die "invalid release tag: $tag" ;;
      esac
      ;;
    *)
      die "invalid release tag (expected vX.Y.Z): $tag"
      ;;
  esac
}

resolve_version() {
  if [ -n "$VERSION" ]; then
    case "$VERSION" in
      v*) tag="$VERSION" ;;
      *) tag="v$VERSION" ;;
    esac
    validate_tag "$tag"
    printf '%s' "$tag"
    return
  fi

  json="$(fetch_text "$API_URL")" || die "failed to query latest release from $API_URL"
  tag="$(printf '%s\n' "$json" | sed -n 's/.*"tag_name"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' | head -n 1)"
  if [ -z "$tag" ]; then
    die "could not determine latest release tag from GitHub API"
  fi
  validate_tag "$tag"
  printf '%s' "$tag"
}

check_path_hint() {
  case ":${PATH:-}:" in
    *":${BIN_DIR}:"*) return ;;
  esac
  say ""
  say "Note: ${BIN_DIR} is not in your PATH yet. Add it with:"
  shell_name="$(basename "${SHELL:-sh}")"
  case "$shell_name" in
    fish)
      say "  fish_add_path \"${BIN_DIR}\""
      ;;
    zsh)
      say "  echo 'export PATH=\"${BIN_DIR}:\$PATH\"' >> ~/.zshrc && . ~/.zshrc"
      ;;
    bash)
      say "  echo 'export PATH=\"${BIN_DIR}:\$PATH\"' >> ~/.bashrc && . ~/.bashrc"
      ;;
    *)
      say "  export PATH=\"${BIN_DIR}:\$PATH\""
      ;;
  esac
}

# True when this flake URL follows the default branch or main. Those refs can
# resolve to a commit before Cachix has it. `release` moves only after the push.
nix_url_follows_uncached_tip() {
  url="$1"
  case "$url" in
    flake:*) url="${url#flake:}" ;;
  esac
  url="${url%%#*}"
  url="${url%%\?*}"
  case "$url" in
    "github:${REPO}"|"github:${REPO}/"|"github:${REPO}/main"|"github:${REPO}/main/")
      return 0
      ;;
    *)
      return 1
      ;;
  esac
}

install_nixos() {
  need_cmd nix
  say "Detected NixOS — installing/updating Shiv via nix profile from the cached release branch (baxter-society.cachix.org)."
  say "(Pass --appimage if you prefer the self-updating AppImage instead.)"
  flake_ref="github:${REPO}/release"
  if [ -n "$VERSION" ]; then
    tag="$(resolve_version)"
    flake_ref="github:${REPO}/${tag}"
  fi

  existing=""
  existing_url=""
  if nix profile list >/dev/null 2>&1; then
    parsed="$(nix profile list 2>/dev/null | awk -v repo="$REPO" '
      BEGIN { done = 0; name = ""; url = "" }
      function finish(n, u) {
        if (done || n == "") return
        if (index(u, repo) > 0 || index(n, "shiv") > 0) {
          printf "%s|%s\n", n, u
          done = 1
        }
      }
      /^Name:[[:space:]]+/ { name = $2; next }
      /^Original flake URL:/ {
        url = $0
        sub(/^[^:]*:[[:space:]]+/, "", url)
        next
      }
      /^$/ {
        finish(name, url)
        if (done) exit
        name = ""
        url = ""
        next
      }
      $0 ~ repo || $0 ~ /packages\..*\.shiv/ {
        if (name != "") next
        if ($1 ~ /^[0-9]+$/) {
          legacy = $2
          sub(/^flake:/, "", legacy)
          sub(/#.*$/, "", legacy)
          finish($1, legacy)
          if (done) exit
        }
      }
      END { finish(name, url) }
    ')"
    if [ -n "$parsed" ]; then
      existing="${parsed%%|*}"
      existing_url="${parsed#*|}"
    fi
  fi

  # Upgrade in place when this entry already tracks release (or a tag the user
  # did not ask to replace). Default-branch and main installs are reinstalled
  # onto release so the next upgrade stays on the cached branch.
  if [ -n "$existing" ] && [ -z "$VERSION" ] && ! nix_url_follows_uncached_tip "$existing_url"; then
    say "Upgrading existing Nix profile entry (${existing})..."
    nix profile upgrade --accept-flake-config "$existing" \
      || nix profile upgrade --accept-flake-config '.*shiv.*'
  else
    if [ -n "$existing" ]; then
      say "Replacing existing Nix profile entry (${existing}) with ${flake_ref}..."
      nix profile remove "$existing" || true
    fi
    say "Installing ${flake_ref} into your Nix profile..."
    nix profile install --accept-flake-config "$flake_ref"
  fi
  say "Done! Run 'shiv' to launch the app or 'shiv status' from your terminal."
}

install_linux_desktop_assets() {
  appimage="$1"
  workdir="$2"
  apps_dir="${DATA_HOME}/applications"
  icons_dir="${DATA_HOME}/icons/hicolor/256x256/apps"
  mkdir -p "$apps_dir" "$icons_dir"

  # Try extracting icon from the AppImage (linuxdeploy places the real file under usr/share/icons)
  if (cd "$workdir" && APPIMAGE_EXTRACT_AND_RUN=1 "$appimage" --appimage-extract "usr/share/icons/hicolor/*/apps/shiv.png" >/dev/null 2>&1); then
    icon_src="$(find "${workdir}/squashfs-root" -name "shiv.png" -type f 2>/dev/null | head -n 1 || true)"
    if [ -n "$icon_src" ] && [ -f "$icon_src" ]; then
      cp "$icon_src" "${icons_dir}/shiv.png"
    fi
  fi

  cat > "${apps_dir}/shiv.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=Shiv
GenericName=Deadlock Mod Manager
Comment=Lean, fast mod manager for Deadlock
Exec="${BIN_DIR}/shiv" %u
Icon=shiv
Terminal=false
StartupNotify=true
Categories=Game;Utility;
Keywords=Deadlock;Mods;Valve;
StartupWMClass=shiv
MimeType=x-scheme-handler/deadlock-mod-manager;x-scheme-handler/deadlock-modmanager;x-scheme-handler/dlmm;x-scheme-handler/grimoire;x-scheme-handler/gb1click;
EOF

  if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "$apps_dir" >/dev/null 2>&1 || true
  fi
  if command -v xdg-mime >/dev/null 2>&1; then
    for scheme in deadlock-mod-manager deadlock-modmanager dlmm grimoire gb1click; do
      xdg-mime default shiv.desktop "x-scheme-handler/${scheme}" >/dev/null 2>&1 || true
    done
  fi
}

install_linux_appimage() {
  arch="${SHIV_INSTALL_ARCH:-$(uname -m)}"
  case "$arch" in
    x86_64|amd64) ;;
    aarch64|arm64)
      die "Prebuilt Linux AppImages are x86_64 only. On aarch64 Linux, install via Nix (nix profile install --accept-flake-config github:${REPO}/release) or build from source."
      ;;
    *)
      die "Unsupported Linux architecture: ${arch}"
      ;;
  esac

  tag="$(resolve_version)"
  ver="${tag#v}"
  asset="Shiv-${ver}-x86_64.AppImage"
  url="${DOWNLOAD_BASE}/${tag}/${asset}"

  workdir="$(mktemp -d)"
  trap 'rm -rf "$workdir"' EXIT

  say "Downloading ${asset}..."
  fetch_asset "$url" "${workdir}/${asset}"
  fetch_asset "${url}.sha256" "${workdir}/${asset}.sha256"
  verify_sha256 "${workdir}/${asset}" "${workdir}/${asset}.sha256"
  say "Verified SHA-256 checksum."
  verify_minisig_if_available "${workdir}/${asset}" "${url}.minisig" "${workdir}/${asset}.minisig"

  app_dir="${DATA_HOME}/shiv"
  app_path="${app_dir}/Shiv.AppImage"
  mkdir -p "$app_dir" "$BIN_DIR"
  chmod 755 "${workdir}/${asset}"
  mv "${workdir}/${asset}" "${app_path}.tmp"
  mv "${app_path}.tmp" "$app_path"

  # Wrapper execs Shiv.AppImage directly so $APPIMAGE points at $app_path
  # (keeping in-app self-updates working) while transparently enabling
  # extract-and-run when /dev/fuse or libfuse.so.2 is unavailable (e.g. Ubuntu 24.04).
  cat > "${BIN_DIR}/shiv.tmp" <<EOF
#!/bin/sh
if [ ! -r /dev/fuse ] || [ ! -w /dev/fuse ]; then
  export APPIMAGE_EXTRACT_AND_RUN=1
elif ! PATH="\$PATH:/sbin:/usr/sbin" ldconfig -p 2>/dev/null | grep -q 'libfuse\.so\.2'; then
  export APPIMAGE_EXTRACT_AND_RUN=1
fi
exec "${app_path}" "\$@"
EOF
  chmod 755 "${BIN_DIR}/shiv.tmp"
  mv "${BIN_DIR}/shiv.tmp" "${BIN_DIR}/shiv"

  install_linux_desktop_assets "$app_path" "$workdir"

  say "Installed Shiv ${tag} to ${app_path}"
  say "CLI available at ${BIN_DIR}/shiv (try: shiv status)"
  check_path_hint
}

install_macos_experimental() {
  arch="${SHIV_INSTALL_ARCH:-$(uname -m)}"
  say "================================================================"
  say "Note: macOS support is EXPERIMENTAL and binaries are unsigned"
  say "(ad-hoc signed, not Apple notarized)."
  say "================================================================"
  if [ "$arch" != "arm64" ]; then
    warn "macOS releases are built for Apple Silicon (arm64); detected ${arch}. Rosetta 2 or building from source may be required."
  fi

  need_cmd ditto
  tag="$(resolve_version)"
  ver="${tag#v}"
  asset="Shiv-${ver}-macos.zip"
  url="${DOWNLOAD_BASE}/${tag}/${asset}"

  workdir="$(mktemp -d)"
  trap 'rm -rf "$workdir"' EXIT

  say "Downloading ${asset}..."
  fetch_asset "$url" "${workdir}/${asset}"
  fetch_asset "${url}.sha256" "${workdir}/${asset}.sha256"
  verify_sha256 "${workdir}/${asset}" "${workdir}/${asset}.sha256"
  say "Verified SHA-256 checksum."
  verify_minisig_if_available "${workdir}/${asset}" "${url}.minisig" "${workdir}/${asset}.minisig"

  ditto -x -k "${workdir}/${asset}" "${workdir}/extract"
  [ -d "${workdir}/extract/Shiv.app" ] || die "Shiv.app not found in ${asset}"

  if [ -w "/Applications" ]; then
    app_parent="/Applications"
  else
    app_parent="${HOME}/Applications"
    mkdir -p "$app_parent"
  fi
  app_dest="${app_parent}/Shiv.app"
  rm -rf "$app_dest"
  mv "${workdir}/extract/Shiv.app" "$app_dest"

  mkdir -p "$BIN_DIR"
  ln -sf "${app_dest}/Contents/MacOS/shiv" "${BIN_DIR}/shiv"

  say "Installed Shiv ${tag} (Experimental) to ${app_dest}"
  say "CLI symlinked at ${BIN_DIR}/shiv (try: shiv status)"
  say "If macOS Gatekeeper blocks first launch, run:"
  say "  xattr -dr com.apple.quarantine \"${app_dest}\""
  check_path_hint
}

do_uninstall() {
  removed=0
  for p in \
    "${DATA_HOME}/shiv/Shiv.AppImage" \
    "${BIN_DIR}/shiv" \
    "${DATA_HOME}/applications/shiv.desktop" \
    "${DATA_HOME}/icons/hicolor/256x256/apps/shiv.png"
  do
    if [ -e "$p" ] || [ -L "$p" ]; then
      rm -f "$p"
      say "Removed $p"
      removed=1
    fi
  done
  if [ -d "${DATA_HOME}/shiv" ]; then
    rmdir "${DATA_HOME}/shiv" 2>/dev/null || true
  fi
  for app_dir in "/Applications/Shiv.app" "${HOME}/Applications/Shiv.app"; do
    if [ -d "$app_dir" ] && [ -w "$(dirname "$app_dir")" ]; then
      rm -rf "$app_dir"
      say "Removed $app_dir"
      removed=1
    fi
  done
  if [ "$removed" -eq 0 ]; then
    say "No Shiv installation found in ${BIN_DIR} or ${DATA_HOME}/shiv."
  else
    say "Shiv uninstalled (your Deadlock mods and config were left untouched)."
  fi
}

while [ "$#" -gt 0 ]; do
  case "$1" in
    --version)
      shift
      [ "$#" -gt 0 ] || die "--version requires a value"
      VERSION="$1"
      ;;
    --version=*)
      VERSION="${1#--version=}"
      [ -n "$VERSION" ] || die "--version requires a value"
      ;;
    --appimage)
      FORCE_APPIMAGE=1
      ;;
    --nix)
      FORCE_NIX=1
      ;;
    --dir)
      shift
      [ "$#" -gt 0 ] || die "--dir requires a path"
      BIN_DIR="$1"
      ;;
    --dir=*)
      BIN_DIR="${1#--dir=}"
      [ -n "$BIN_DIR" ] || die "--dir requires a path"
      ;;
    --uninstall)
      UNINSTALL=1
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    *)
      die "unknown option: $1 (try --help)"
      ;;
  esac
  shift
done

if [ "$UNINSTALL" -eq 1 ]; then
  do_uninstall
  exit 0
fi

OS="${SHIV_INSTALL_OS:-$(uname -s)}"
case "$OS" in
  Linux)
    IS_NIXOS=0
    if [ "${SHIV_INSTALL_NIXOS:-0}" = "1" ] || [ -f /etc/NIXOS ]; then
      IS_NIXOS=1
    fi
    if [ "$FORCE_NIX" -eq 1 ] || { [ "$IS_NIXOS" -eq 1 ] && [ "$FORCE_APPIMAGE" -eq 0 ]; }; then
      install_nixos
    else
      install_linux_appimage
    fi
    ;;
  Darwin)
    install_macos_experimental
    ;;
  *)
    die "Unsupported OS: ${OS}. For Windows, run: irm https://baxter-society.github.io/shiv/install.ps1 | iex"
    ;;
esac
