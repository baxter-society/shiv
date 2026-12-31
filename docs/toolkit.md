# Toolkit decision history

> Historical note: Shiv moved from the Task 0 Slint spike (`winit-software`) to
> Rust + Rune (`anomalyco/rune`, `wgpu`) for `v0.1.0–v0.31.0`, and is now
> rewriting onto pure **Blood `v0.0.23`** with vendored **`pkg/ui`**
> (`wgpu-native v29.0.1.1` via `grisetio/blood-nix` `40f6e6e`). See
> [AGENTS.md](../AGENTS.md), [docs/blood-ui-gaps.md](blood-ui-gaps.md), and
> [docs/perf-results.md](perf-results.md) for current architecture and
> measurements.

## Current Toolkit Choice: Blood `v0.0.23` + `pkg/ui`

- **Why Blood + `pkg/ui`:** Retained-mode native GPU UI (`wgpu-native v29.0.1.1`)
  with zero Electron/WebView runtime, strict capability confinement (`caps`),
  linear/affine ownership checks, `@budget(max_heap_allocs: 0)` hot-path
  verification, built-in `ui.Scene` headless testing, and `--headless-render`
  PNG screenshots.
- **Linux platform notes:** Wayland/X11 + FreeType/Fontconfig/HarfBuzz via
  `blood-ui`, plus Shiv's surgical `pkg/ui/linux/wayland_linux.c` URI-drop
  hook (`blood_linux_drain_file_drops`) and `blood/shiv_platform` for bounded
  archive extraction, `xdg-open`/portal pickers, clipboard, and `AF_UNIX` IPC.
- **Known remaining gaps:** tracked live in [docs/blood-ui-gaps.md](blood-ui-gaps.md).

---

## Historical Task 0 Spike (Slint 1.18.1, archived)

**Original spike decision: Slint 1.18.1 with the software renderer (`winit-software`).**
Select it with `SLINT_BACKEND=winit-software` or by building Slint with only
`renderer-software` (plus `backend-winit`, `backend-winit-wayland`) so no GPU stack is linked.
femtovg (130 MB) and skia (145 MB) also passed but cost 4–5x the RSS; software was the lowest-RSS passing renderer.

### Setup

- Machine: Arch Linux, Hyprland (Wayland), Rust 1.98.1, Slint 1.18.1.
- Window was tiled by Hyprland to 941x1030 on monitor 0 (100 Hz) in every run.
- 1,000 rows, `ListView` (virtualised). Each row: 240x135 RGBA image and two text lines.
- Scripted scroll: 1.5 s warm-up, then 3,000 px/s auto-scroll for 10 s.
- RSS: `VmRSS` from `/proc/self/status`, once after warm-up and once after scroll.

### Results (monitor refresh 100 Hz, one frame = 10.0 ms)

| Renderer | RSS after load | RSS after scroll | Median | p95 | p99 | Max | Frames < 16.7 ms | Result |
|---|---|---|---|---|---|---|---|---|
| femtovg (run 1) | 118.1 MB | 130.2 MB | 10.00 ms | 10.25 ms | 10.65 ms | 20.37 ms | 99.8% | pass |
| femtovg (run 2) | 117.9 MB | 129.9 MB | 9.99 ms | 10.31 ms | 10.66 ms | 11.99 ms | 100% | pass |
| skia (run 1) | 143.0 MB | 143.6 MB | 9.97 ms | 10.20 ms | 10.34 ms | 11.88 ms | 100% | pass (narrow RSS margin) |
| skia (run 2) | 144.1 MB | 144.6 MB | 9.57 ms | 10.13 ms | 10.32 ms | 12.03 ms | 100% | pass (narrow RSS margin) |
| software (runs 1-3) | 30.0-30.3 MB | 30.3-30.6 MB | n/a | n/a | n/a | n/a | n/a | pass |

Software rendering kept the event loop ticking every 1 ms (full core CPU), so
per-frame percentiles were discarded and headroom on 144 Hz / 1440p+ remained
unproven. Moving to GPU-accelerated Rune and subsequently Blood `pkg/ui`
addressed both idle CPU and high-refresh scroll latency.
