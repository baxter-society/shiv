# Shiv — Brass Noir Promo Film, Throwing Knife Icon & Web/In-App FX

Isolated creative suite (`shiv_film/`, decoupled from Code-CI via `paths-ignore` in `.github/workflows/blood-ci.yml`) for **Shiv** (`v0.34.0`, pure **Blood `v0.0.24`**).

## Creative Brief (Adapted for Shiv)

- **Product:** **Shiv** — Native GPU Deadlock mod manager written in pure Blood (`pkg/ui` + `wgpu-native v29.0.1.1`). Fast, zero Electron/WebView bloat, built-in CompLock, post-patch mod repair, Vault-backed profiles, and Discord RPC.
- **4 Core Pillars:**
  1. **Linux Native** (Wayland/Vulkan, X11, Windows & exp. macOS)
  2. **10.66 MB ELF · 21 µs Search** (5.0× smaller than Rust `0.33.1`, SoA `CatalogIndex`)
  3. **Full `0.34.0` Parity** (Browse, Multi-shard Installed, Repair, CompLock, Crosshair, Vault Profiles, 53 Themes, 8 Locales)
  4. **Always Free (GPL-3.0)** (Zero telemetry, zero account lock-in, open source)
- **Visual Metaphor & World:** Continuous dark volcanic basalt/slate wall extending past every camera frustum edge — never a floating block, never generic sci-fi neon. Burnished aged brass (`#C9A84C`) kintsugi micro-engraving channels (organic Murray's Law S-curves) + localized wet oil sheen (`roughness 0.02`, `coat 1.0`) contrasting against dry matte stone (`roughness 0.78–0.88`, `coat 0.0`).
- **Signature Mark (New Concept):** Faceted **Art-Deco Throwing Knife ("Wurfmesser")** with spearpoint steel blade, center ridge, brass fuller notches, and circular **ring pommel** — unmistakable as a throwing knife down to `16×16`.
- **Master Clock:** **120 BPM** at **60 fps** (`30 frames/beat`, `1440` frames = `24.000 s`). One clock drives 3D blade impact, damped oscillation, Fresnel/point-light pulses, `0.35–0.38 %` camera breathe, UI act cuts, and audio mastering (`-16.5 LUFS`, `<= -1.6 dBTP`).

## Timeline (`24.000 s`, `1440` frames @ `60 fps`, `120 BPM`)

| Act | Time / Frames | Tool | Action & Pillar |
| --- | --- | --- | --- |
| **I — The Strike** | `0.0–4.0 s` (`f0..240`) | Baku (OPTIX + OIDN) + Bloodshot Matte | Basalt wall → Throwing Knife plunges & strikes at exact `f30` (Beat 1) → damped steel ring + brass kintsugi pulse + `SHIV` mark |
| **II — Speed & Discovery** | `4.0–8.5 s` (`f240..510`) | Bloodshot (`1080p60` real UI plates) | Browse 14k+ mods (`21 µs` search) → Mod Detail view · **`10.66 MB` NATIVE ELF · `21 µs` SEARCH** |
| **III — Control & Repair** | `8.5–13.0 s` (`f510..780`) | Bloodshot (`1080p60` real UI plates) | Installed multi-shard Load Order → Post-Patch Repair (3 tabs, fixable → repaired) · **LOAD ORDER · POST-PATCH REPAIR** |
| **IV — Mastery & Freedom** | `13.0–18.0 s` (`f780..1080`) | Bloodshot (`1080p60` real UI plates) | CompLock (`+50% FPS` FOV & Damage) → Crosshair Studio → Vault Profiles (`mp1:`) + 53 Themes / 8 Locales (`zh-hans`) · **LINUX WAYLAND · VULKAN · ALWAYS FREE** |
| **V — Endcard** | `18.0–24.0 s` (`f1080..1440`) | Baku (OPTIX + OIDN) + Bloodshot Matte | Throwing Knife anchored left; velvet-dark calm right half for `SHIV`, Throwing Knife emblem, 4 pillars & `github.com/baxter-society/shiv` |

## Directory Layout

- `baku/` — Blood scene & chunked OPTIX render scripts (`smoke_bench.blood`, `shiv_armory.blood`)
- `bloodshot/` — Bloodshot 2.5D UI showcase, matte compositing & audio mastering (`shiv_promo.blood`)
- `sfx/` — Normalized 48 kHz Stereo `-3 dBFS` ElevenLabs signature SFX (`blade_whoosh.wav`, `blade_strike.wav`, `brass_latch.wav`, `clock_pulse.wav`)
- `brand/` — Throwing Knife icon candidates, side-by-side comparison sheet, SVG & `16..1024` PNG exports + clean alpha mark
- `fx/` — Drop-in Blood `ui.canvas` animated blade glint (`shiv_logo_blade.blood`) & standalone Web hero (`web-hero-fx.{html,css}`)
- `out/` — Final web MP4 (`shiv-promo-web.mp4`, `< 15 MiB`, BT.709, `+faststart`), poster (`png`/`webp`), and `contact-sheet.png`

## Reproduction

- **Baku (host, outside `nix develop`):** `LD_LIBRARY_PATH="/run/opengl-driver/lib:${LD_LIBRARY_PATH:-}" ba run shiv_film/baku/shiv_armory.blood -- --mode intro --start 0 --end 60`
- **Bloodshot:** via `../bloodshot/scripts/bloodshot` (keep `../baku` and `../bloodshot` 100% git-clean)
- **Compositing:** exact 3-stage `ffmpeg` `gbrp` premultiplied matte blend (`overlay_bg=1` black + `overlay_bg=2` white with `CinemaGrade.none()`)
