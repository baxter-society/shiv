<p align="center">
  <img src="style/png/shiv-banner-dark.png" alt="Shiv: High-performance native Deadlock mod manager built in Blood." width="100%">
</p>

<p align="center">
  <a href="LICENSE"><img alt="License: GPL-3.0" src="https://img.shields.io/badge/license-GPL--3.0-c9a84c?labelColor=121110"></a>
  <img alt="Built with Blood v0.0.26" src="https://img.shields.io/badge/built%20with-Blood%20v0.0.26-c9a84c?labelColor=121110">
  <img alt="UI: pkg/ui (EGL/GLES 3.0)" src="https://img.shields.io/badge/UI-pkg%2Fui%20(EGL%2FGLES%203.0)-c9a84c?labelColor=121110">
  <img alt="Platform: Linux, Windows, and macOS (Experimental)" src="https://img.shields.io/badge/platform-Linux%20%7C%20Windows%20%7C%20macOS%20(Exp.)-c9a84c?labelColor=121110">
</p>

**Shiv** is a native GPU mod manager for
[Deadlock](https://store.steampowered.com/app/1422450/Deadlock/) (Linux, Windows, and experimental macOS; best tested on Linux). No Electron or WebView — just a fast native GPU app focused on installing mods, built-in CompLock integration, and low resource usage.

On branch `feat/blood-rewrite`, Shiv is migrating from its shipped Rust + Rune codebase (`crates/`, read-only reference) to pure **Blood `v0.0.26`** (`blood/*`) using the vendored **`pkg/ui`** (Linux EGL 1.5 / GLES 3.0 renderer) toolkit via `grisetio/blood-nix` (`39f16cf`). See [docs/blood-ui-gaps.md](docs/blood-ui-gaps.md) for live Wave 1–4 rewrite status.

> **Project maturity:** Shiv started in November 2026 and is much newer than Deadlock Mod Manager and Grimoire, so it can still have occasional bugs — though it ships with a comprehensive automated test suite and bugs get fixed quickly. There is no 3D model viewer or mature skin tooling (use Grimoire for skins), and the Vault-backed profiles have less real-world field mileage than DMM and Grimoire. See [docs/comparison.md](docs/comparison.md) for an honest breakdown.

## Main features

- **Install and update mods:** Browse and search 14,000+ Deadlock mods (with local cache, GameBanana fallback, and hero head icons in filters & mod cards), drag and drop `.zip`/`.rar`/`.7z`/`.vpk` files, or paste GameBanana / 1-click / direct download links. Update installed mods in place, catch file conflicts, and overflow past Source 2's 99-pak limit. In the Blood rewrite (`blood/shiv_api`), the 36 B `ModRow` SoA `CatalogIndex` averages **`0.021–0.032 ms`** per 14k-mod search (`--release`).
- **CompLock built in ([deadlockconfig.com](https://deadlockconfig.com/)):** CompLock is Deadlock's competitive performance pack (~50% higher FPS). Shiv detects CompLock config and mod updates and updates them directly in place without replacing your `gameinfo.gi` or forcing manual pak file swaps, and loads custom HP Bar and Hitsound builds from the web builder straight into Shiv.
- **Native Discord Rich Presence (opt-in, zero idle overhead):** Reads Deadlock's `-condebug` log to display your live hero portrait (5 art styles), game phase, match mode, party size, optional match timer, and a configurable tracker profile button (`Deadlock Labs`, `Deadchaps`, `Statlocker`, or `Deadlock API`). Runs automatically with zero background threads when off or out of game, or headlessly via Steam Launch Options (`shiv --launch-with-command -- %command%`).
- **Fast and lightweight:** Native GPU UI designed to beat both DMM and Grimoire on startup, idle RAM, background CPU, catalog search, and scroll frame times. Blood `v0.0.24` (`0.34.0` parity) measurements (`10.66 MB` stripped ELF / `5.02 MB` gzipped w/ bundled 5.6 MB repair history & 8 locales, `209/209` tests, `0.021–0.024 ms` 14k-mod search, `69.7 MiB` prior headless render PSS) appear alongside the historical Rust/Rune baseline below. Once your mods are installed, you can launch Deadlock straight from Steam.
- **Mod profiles & portable sharing:** Content-addressed VPK Vault (`citadel/.shiv/blobs/`) with zero-copy reflink/hardlink deduplication and a plain `citadel/addons/` folder (no symlinks required), crash-recoverable switching, offline `.modprofile.json` and Discord-ready `mp1:` share codes (GUI & CLI, two-way compatible with Grimoire), DMM share IDs, and Interchange v1 bundles.
- **Extra tools:** Searchable `gameinfo.gi` ConVar editor with built-in FPS presets (`Pretty`, `Balanced`, `Sweaty`, `Potato`), themes (including live OS/Omarchy accent sync) & 8 languages, post-patch mod repair with preview/undo, and crosshair editor.

## Benchmarks (Linux / Wayland, `lea`)

Historical DMM (`2.4.0`), Grimoire (`1.35.1`), and Rust/Rune Shiv (`0.28.0–0.31.0`) rows come from [`docs/perf-results.md`](docs/perf-results.md) (3-run medians via [`scripts/bench_compare.py`](scripts/bench_compare.py)). Blood Shiv (`0.1.0`) and Rust Shiv (`0.33.1` binary/CLI) rows were measured locally on `lea` (Ryzen 7 9800X3D, RTX 4090, driver `620.85.02`); full methodology and caveats are in [docs/perf-results-blood.md](docs/perf-results-blood.md).

| Metric | DMM (`2.4.0`)* | Grimoire (`1.35.1`)* | Rust/Rune Shiv (`0.28–0.33.1`) | **Blood Shiv (`0.34.0`, `v0.0.24`)** |
| --- | --- | --- | --- | --- |
| Stripped ELF / gzipped | `76 MB` pkg* | `163 MB` pkg* | `53.46 MB` / `23.72 MB` (`0.33.1` local) | **`10.66 MB` / `5.02 MB`** (`5.0×` smaller w/ full parity & 5.6 MB assets) |
| Package / Nix runtime closure | `76 MB` / `1.2 GiB`* | `163 MB` / `1.6 GiB`* | `150.9 MiB` (`0.33.1` local) | **`~122.3 MiB`** (`117.7 MiB` `ldd` + ELF) |
| Cold CLI `--version` / `--help` | — | — | `1.07 ms` / `0.98 ms` (`0.33.1` local) | `2.04 ms` / `1.86 ms` (dyn-link overhead) |
| Startup to window mapped | `203 ms`* | `529 ms`* | `45 ms` (`0.28.0`)* | *pending live worker sweep* |
| Steady-state PSS / Anon (RAM) | `752 MB` / `574 MB` BG* | `594 MB` / `278 MB` BG* | `156 MB` / `83 MB` BG (`0.28.0`)* | **`69.7 MiB` / `35.8 MiB`** (headless 600f)† |
| Background CPU (60 s idle) | `3.62 s` (`6.04%`)* | `1.17 s` (`1.96%`)* | `0.005 s` (`0.008%`)* | *pending live worker sweep* |
| GPU VRAM (FG / BG) | `6 MiB` / `6 MiB`* | `103 MiB` / `103 MiB`* | `85 MiB` / `63 MiB` (`0.28.0`)* | *pending live worker sweep* |
| 14k-mod catalog search (`--release`) | — | — | `0.28–2.15 ms` (`0.31.0` probe)* | **`0.021–0.024 ms`** (`shiv_api` SoA bench) |
| 14k-mod `"SHVC"` disk load (`--release`) | — | — | — | **`2.35 ms`** (`6.78 MiB` blob) |
| Peak Blood heap (`--alloc --heap-live`) | — | — | — | **`6.4 MiB`** (`880` allocs, `0 B` live at exit) |

\* Historical numbers from [docs/perf-results.md](docs/perf-results.md). † Headless GPU render (`--scene browse-brass --size 1440x810 --frames 600`, `6` threads; `screenshot()` readback spikes `VmRSS` to `360.6 MiB` / `PSS` `137.9 MiB`).

Follow-up `v0.31.0` Rust/Rune passes on the same host brought startup to `44.8 ms`, idle VRAM to `55 MiB`, keystroke catalog search rebuilds to `0.28–2.15 ms` (`0` frames > 16 ms), 60 s scroll median to `1.16 ms` (`0` encode frames > 16 ms), and stripped Linux ELF size to `43.8 MiB` (`45.95 MB`).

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

Download from the [latest release](https://github.com/baxter-society/shiv/releases/latest):

- `Shiv-<version>-x64-setup.exe` — per-user installer (no admin rights required; adds `shiv` to `PATH`).
- `Shiv-<version>-x64-portable.exe` — standalone portable binary.

Windows binaries are not Authenticode-signed yet, so SmartScreen may warn you (**More info → Run anyway**). Every release includes `.minisig` and `.sha256` verification files. See [CODE-SIGNING-POLICY.md](CODE-SIGNING-POLICY.md).

### macOS (Experimental — manual download)

> **Experimental:** macOS support is early and less tested than Linux/Windows. Release bundles (`Shiv-<version>-macos.zip`) are built for Apple Silicon (`arm64`) and are ad-hoc signed (not Apple notarized).

Use the one-line installer above, or download `Shiv-<version>-macos.zip` from the [latest release](https://github.com/baxter-society/shiv/releases/latest), unzip `Shiv.app` into `/Applications`, and if Gatekeeper blocks first launch run `xattr -dr com.apple.quarantine /Applications/Shiv.app`.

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

The flake exports `packages.<system>.default` (alias `packages.<system>.shiv`) for `x86_64-linux`, `aarch64-linux`, and `aarch64-darwin` (built via `grisetio/blood-nix` `39f16cf` on `feat/blood-rewrite`). Update later with `nix flake update shiv`.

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

## Development (Blood `v0.0.26`)

> **Toolchain trap:** if your host `PATH` has Blood `0.0.22`, always run commands inside `nix develop` (provides Blood `v0.0.26` + Linux EGL 1.5 / GLES 3.0 renderer via `grisetio/blood-nix` `39f16cf`).

```sh
git clone https://github.com/baxter-society/shiv.git
cd shiv
nix develop -c blood check
nix develop -c blood lint kv_parser vpk_parser source2 shiv_platform shiv_api shiv_core shiv_repair shiv_app shiv_ui
nix develop -c blood test kv_parser vpk_parser source2 shiv_platform shiv_api shiv_core shiv_repair shiv_app
nix develop -c blood build shiv_ui.main -o target/shiv
nix develop -c ./target/shiv --scene settings-brass --headless-render /tmp/settings-brass.png
nix build
```

Contributor rules and engineering docs: [AGENTS.md](AGENTS.md), [docs/engineering-core.md](docs/engineering-core.md), [docs/code-quality.md](docs/code-quality.md), [docs/blood-ui-gaps.md](docs/blood-ui-gaps.md), [docs/proof-plan.md](docs/proof-plan.md).

## License & credits

GPL-3.0 ([LICENSE](LICENSE)). Mod data comes from the [Deadlock Mods](https://deadlockmods.app) API and [GameBanana](https://gamebanana.com). Thanks to [luxus](https://github.com/luxus) and the [Deadlock Mod Manager](https://github.com/deadlock-mod-manager/deadlock-mod-manager) team. Not affiliated with Valve.
