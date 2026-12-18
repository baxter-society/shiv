<p align="center">
  <img src="style/png/shiv-banner-dark.png" alt="Shiv: High-performance native Deadlock mod manager built in Rust." width="100%">
</p>

<p align="center">
  <a href="LICENSE"><img alt="License: GPL-3.0" src="https://img.shields.io/badge/license-GPL--3.0-c9a84c?labelColor=121110"></a>
  <img alt="Built with Rust" src="https://img.shields.io/badge/built%20with-Rust-c9a84c?labelColor=121110">
  <img alt="UI: Rune" src="https://img.shields.io/badge/UI-Rune-c9a84c?labelColor=121110">
  <img alt="Platform: Linux, Windows, and macOS (Experimental)" src="https://img.shields.io/badge/platform-Linux%20%7C%20Windows%20%7C%20macOS%20(Exp.)-c9a84c?labelColor=121110">
</p>

**Shiv** is a native Rust mod manager for
[Deadlock](https://store.steampowered.com/app/1422450/Deadlock/) (Linux, Windows, and experimental macOS; best tested on Linux). No Electron or WebView — just a fast native GPU app focused on installing mods, built-in CompLock integration, and low resource usage.

> **Project maturity:** Shiv started in November 2026 and is much newer than Deadlock Mod Manager and Grimoire, so it can still have occasional bugs — though it ships with a comprehensive automated test suite and bugs get fixed quickly. There is no 3D model viewer or mature skin tooling (use Grimoire for skins), and the new Vault-backed profiles have less real-world field mileage than DMM and Grimoire. See [docs/comparison.md](docs/comparison.md) for an honest breakdown.

## Main features

- **Install and update mods:** Browse and search 14,000+ Deadlock mods (with local cache, GameBanana fallback, `<2.2 ms` keystroke filtering, and hero head icons in filters & mod cards), drag and drop `.zip`/`.rar`/`.7z`/`.vpk` files, or paste GameBanana / 1-click / direct download links. Update installed mods in place, catch file conflicts, and overflow past Source 2's 99-pak limit.
- **CompLock built in ([deadlockconfig.com](https://deadlockconfig.com/)):** CompLock is Deadlock's competitive performance pack (~50% higher FPS). Shiv detects CompLock config and mod updates and updates them directly in place without replacing your `gameinfo.gi` or forcing manual pak file swaps, and loads custom HP Bar and Hitsound builds from the web builder straight into Shiv.
- **Native Discord Rich Presence (opt-in, zero idle overhead):** Reads Deadlock's `-condebug` log to display your live hero portrait (5 art styles), game phase, match mode, party size, optional match timer, and a configurable tracker profile button (`Deadlock Labs`, `Deadchaps`, `Statlocker`, or `Deadlock API`). Runs automatically with zero background threads when off or out of game, or headlessly via Steam Launch Options (`shiv --launch-with-command -- %command%`).
- **Much faster and lighter than the competition:** Native Rust GPU UI that beats both DMM and Grimoire on startup (`45 ms` vs `203 ms` / `529 ms`), idle RAM (`156 MB` PSS vs `752 MB` / `594 MB`), background CPU (`0.008%` vs `6.04%` / `1.96%`), `0.28–2.15 ms` catalog search rebuilds, and `1.16 ms` median 60 s scroll frame time. See [docs/perf-results.md](docs/perf-results.md). Once your mods are installed, you can launch Deadlock straight from Steam.
- **Mod profiles & portable sharing:** Content-addressed VPK Vault (`citadel/.shiv/blobs/`) with zero-copy reflink/hardlink deduplication and a plain `citadel/addons/` folder (no symlinks required), crash-recoverable switching, offline `.modprofile.json` and Discord-ready `mp1:` share codes (GUI & CLI, two-way compatible with Grimoire), DMM share IDs, and Interchange v1 bundles.
- **Extra tools:** Searchable `gameinfo.gi` ConVar editor with built-in FPS presets (`Pretty`, `Balanced`, `Sweaty`, `Potato`), themes (including live OS/Omarchy accent sync) & 8 languages, post-patch mod repair with preview/undo, and crosshair editor.

## Benchmarks (Linux / Wayland, all 3 apps running)

Median of 3 runs on the same machine (`lea`: Ryzen 7 9800X3D, RTX 4090, NixOS/Hyprland; DMM & Grimoire on `2026-12-10`, Shiv `0.28.0` on `2026-12-11`) via [`scripts/bench_compare.py`](scripts/bench_compare.py). Full details in [docs/perf-results.md](docs/perf-results.md).

| Metric | DMM (`2.4.0`) | Grimoire (`1.35.1`) | **Shiv (`0.28.0`)** |
| --- | --- | --- | --- |
| Startup to window mapped | `203 ms` | `529 ms` | **`45 ms`** |
| Background RAM (PSS / RSS, 60 s) | `752 MB` / `1,049 MB` | `594 MB` / `1,099 MB` | **`156 MB` / `251 MB`** |
| Background CPU (60 s idle) | `3.62 s` (`6.04%`) | `1.17 s` (`1.96%`) | **`0.005 s` (`0.008%`)** |
| GPU VRAM (FG / BG) | `6 MiB` / `6 MiB` | `103 MiB` / `103 MiB` | **`85 MiB` / `63 MiB`** |
| Package / Nix runtime closure | `76 MB` / `1.2 GiB` | `163 MB` / `1.6 GiB` | **`48 MB` / `148 MiB`** |

Follow-up `v0.31.0` memory and catalog hot-path passes on the same host brought startup to `44.8 ms`, idle VRAM to `55 MiB`, keystroke catalog search rebuilds to `0.28–2.15 ms` (`0` frames > 16 ms), 60 s scroll median to `1.16 ms` (`0` encode frames > 16 ms), and stripped Linux ELF size to `43.8 MiB` (`45.95 MB`).

## Install

### Quick install / update (recommended)

**Linux, NixOS, and macOS (Experimental):**

```sh
curl -fsSL https://baxter-society.github.io/shiv/install.sh | sh
```

- **Linux (Ubuntu, Arch, Fedora, Debian, SteamOS, Bazzite, etc.):** downloads and verifies the latest AppImage, installs it to `~/.local/share/shiv/Shiv.AppImage`, puts the `shiv` CLI on `~/.local/bin/shiv` (with automatic FUSE-less fallback and working in-app self-updates), and registers the desktop launcher icon and 1-click URI handlers.
- **NixOS:** auto-detects `/etc/NIXOS` and installs/upgrades via `nix profile` from the cached `release` branch (`baxter-society.cachix.org`). Pass `sh -s -- --appimage` if you prefer the self-updating AppImage.
- **macOS (Experimental):** installs `Shiv.app` (Apple Silicon, unsigned/ad-hoc signed) into `/Applications` (or `~/Applications`) and symlinks `~/.local/bin/shiv`.
- Re-run the same command anytime to update, or pass `sh -s -- --uninstall` to remove Shiv.

**Windows (PowerShell):**

```powershell
irm https://baxter-society.github.io/shiv/install.ps1 | iex
```

Downloads, SHA-256 verifies, and runs the per-user installer silently with 1-click URI registration and `shiv` added to your `PATH` (so `shiv status` works in PowerShell and cmd).

### Windows (manual download)

Download from the [latest release](../../releases/latest):

- `Shiv-<version>-x64-setup.exe` — per-user installer (no admin rights required; adds `shiv` to `PATH`).
- `Shiv-<version>-x64-portable.exe` — standalone portable binary.

Windows binaries are not Authenticode-signed yet, so SmartScreen may warn you (**More info → Run anyway**). Every release includes `.minisig` and `.sha256` verification files. See [CODE-SIGNING-POLICY.md](CODE-SIGNING-POLICY.md).

### macOS (Experimental — manual download)

> **Experimental:** macOS support is early and less tested than Linux/Windows. Release bundles (`Shiv-<version>-macos.zip`) are built for Apple Silicon (`arm64`) and are ad-hoc signed (not Apple notarized).

Use the one-line installer above, or download `Shiv-<version>-macos.zip` from the [latest release](../../releases/latest), unzip `Shiv.app` into `/Applications`, and if Gatekeeper blocks first launch run `xattr -dr com.apple.quarantine /Applications/Shiv.app`.

### Linux: AppImage (manual download)

```sh
chmod +x Shiv-*-x86_64.AppImage
./Shiv-*-x86_64.AppImage
```

### Linux: Flatpak

```sh
flatpak install --user Shiv-*-x86_64.flatpak
flatpak run io.github.baxter_society.shiv
```

Reaches the default Steam folders (native and Flatpak Steam). For a Steam library on another drive:
`flatpak override --user --filesystem=/path/to/library io.github.baxter_society.shiv`.

### NixOS & Nix (Flake)

Prebuilt Linux binaries are cached at `https://baxter-society.cachix.org` (public key `baxter-society.cachix.org-1:le3uet/jxkgxY3mEnUgG3pr1R9f0UPQ+PmX+jaOsPA4=`). Nix users should pin the [`release`](https://github.com/baxter-society/shiv/tree/release) branch: it moves only after that commit's binaries are in the cache, so `nix flake update shiv` keeps using it. Pass `--accept-flake-config` to pull from the cache without editing your Nix config:

```sh
nix run --accept-flake-config github:baxter-society/shiv/release
```

Or install it into your user profile:

```sh
nix profile install --accept-flake-config github:baxter-society/shiv/release
```

For a declarative NixOS or Home Manager setup, add Shiv as a flake input:

```nix
{
  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    shiv.url = "github:baxter-society/shiv/release";
  };

  outputs = { self, nixpkgs, shiv, ... }: {
    nixosConfigurations.my-host = nixpkgs.lib.nixosSystem {
      specialArgs = { inherit shiv; };
      modules = [
        ({ pkgs, shiv, ... }: {
          environment.systemPackages = [
            shiv.packages.${pkgs.stdenv.hostPlatform.system}.default
          ];
        })
      ];
    };
  };
}
```

The flake exports `packages.<system>.default` (alias `packages.<system>.shiv`) for `x86_64-linux` and `aarch64-linux`, including the `.desktop` entry, application icon, and patched runtime RPATH (`wayland`, `vulkan-loader`, `libxkbcommon`, `fontconfig`, `dbus`). For Home Manager, add the same package to `home.packages`. Update later with `nix flake update shiv`.

To follow the latest unreleased commits on `main` instead, pin `github:baxter-society/shiv`. Those commits may not be cached yet, so you may rebuild.

To trust the binary cache permanently on NixOS:

```nix
nix.settings = {
  extra-substituters = [ "https://baxter-society.cachix.org" ];
  extra-trusted-public-keys = [ "baxter-society.cachix.org-1:le3uet/jxkgxY3mEnUgG3pr1R9f0UPQ+PmX+jaOsPA4=" ];
};
```

If you prefer the self-updating AppImage on NixOS, enable `programs.appimage` in `configuration.nix`:

```nix
programs.appimage = {
  enable = true;
  binfmt = true;
};
```

Or run it once without modifying your config: `nix run nixpkgs#appimage-run -- ./Shiv-*-x86_64.AppImage`.

### Arch Linux (AUR)

Not published yet (AUR registration is paused). Use the one-line installer or AppImage above, or build from `packaging/aur/`.

## CLI

Every install method (`install.sh`, `install.ps1`, the Windows installer, or Nix) puts `shiv` on your `PATH`:

```sh
shiv status                              # Game path, active profile, mod/conflict counts, health
shiv list --conflicts                    # List installed mods and overlapping VPK files
shiv install ./my-mod.vpk                # Install a local archive/VPK or GameBanana / 1-click URL
shiv enable "Mod Name"                   # Enable, disable, or remove installed mods
shiv update                              # Update installed catalog mods and CompLock packs/config
shiv complock status                     # Inspect or update CompLock packs and gameinfo.gi config
shiv repair --apply                      # Scan and repair mods broken by a game patch
shiv profiles list                       # List, switch, export, or import mod profiles
shiv self-update                         # Check for and apply the latest Shiv release
```

Run `shiv --help` for all commands and flags.

## Development

```sh
git clone https://github.com/baxter-society/shiv.git
cd shiv
direnv allow               # auto-loads devenv (or flake) on cd
# or manually:
devenv shell               # fast cached dev shell (pinned toolchain + libs + mold)
nix develop                # pinned toolchain + Wayland/fontconfig/Vulkan libs
cargo run --release -p shiv-rune
cargo test --workspace
```

Contributor rules and engineering docs: [AGENTS.md](AGENTS.md), [docs/code-quality.md](docs/code-quality.md), [docs/proof-plan.md](docs/proof-plan.md).

## License & credits

GPL-3.0 ([LICENSE](LICENSE)). Mod data comes from the [Deadlock Mods](https://deadlockmods.app) API and [GameBanana](https://gamebanana.com). Thanks to [luxus](https://github.com/luxus) and the [Deadlock Mod Manager](https://github.com/deadlock-mod-manager/deadlock-mod-manager) team. Not affiliated with Valve.
