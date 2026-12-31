# Blood `v0.0.23` Performance Results (`lea`)

Wave 4 `perf-bench` measurements for the pure **Blood `v0.0.23`** rewrite (`shiv_ui` `0.1.0`, base commit `2744106`) on **`lea`**, compared against the locally installed Rust/Rune binary (`shiv 0.33.1`) and historical `docs/perf-results.md` baselines for Deadlock Mod Manager (`2.4.0`), Grimoire (`1.35.1`), and Rust/Rune Shiv (`0.21.0–0.31.0`).

> **Scope & honesty note:** Every Blood and `shiv 0.33.1` number below came from an actual command run on `lea` in this session. Historical DMM, Grimoire, and Rust `0.21.0–0.31.0` numbers are copied from [docs/perf-results.md](perf-results.md) (recorded on the same `lea` hardware in Dec 2026 under older kernel/driver versions). Live interactive Wayland foreground/background 20 s / 60 s sweeps (`scripts/bench_compare.py`) are not yet run for Blood because live worker wiring (`worker_*.blood`) is landing in parallel.

## Test environment & exact commands

- **Host / OS:** `Linux lea 7.4.0-rc7-cachyos #1-NixOS SMP PREEMPT_DYNAMIC Tue Jan  1 00:00:00 UTC 1980 x86_64 GNU/Linux`
- **CPU:** `AMD Ryzen 7 9800X3D 8-Core Processor` (8 cores / 16 threads)
- **RAM:** `60 GiB`
- **GPU:** `NVIDIA GeForce RTX 4090`, driver `620.85.02`, `24,564 MiB` VRAM
- **Blood `v0.0.24` / Shiv `0.34.0` full-parity binary update (2026-12-26):** Rebuilt after upgrading to Blood `v0.0.24` (`store vintage #e480e909`, `blood-nix 999e0a1`) and landing full Rust `v0.34.0` screen/backend/worker/CLI parity (`209/209` tests passing, `shiv-tool guards --strict` 0 errors / 0 debt): stripped ELF is **`10,659,408 B` (`10.66 MB`)**, `gzip -9` is **`5,022,222 B` (`5.02 MB`)** — still **`5.0×` smaller** than local Rust `0.33.1` (`53.46 MB`) and **`4.7×` smaller** gzipped (`23.72 MB`). RAM/PSS/search numbers below are from the earlier `v0.0.23` Wave 4 sweep and have not yet been re-measured on `v0.0.24`.
- **Local Rust comparison binary:** `/nix/store/kfbw9zxs1bm4pdfalx89r60zfcrm4l6h-shiv-0.33.1/bin/shiv` (`shiv 0.33.1`)

Commands run:

```sh
nix develop . --override-input blood-nix "path:/home/luxus/projects/blood-nix" --no-write-lock-file -c env BLOOD_DB=/tmp/blood-db-perf blood build shiv_ui.main --release -o target/shiv-blood-rel
strip -o target/shiv-blood-stripped target/shiv-blood-rel
stat -c "%s %n" target/shiv-blood-rel target/shiv-blood-stripped
gzip -9c target/shiv-blood-stripped | wc -c
./target/shiv-blood-stripped --scene browse-brass --size 1440x810 --headless-render /tmp/perf-f600.png --frames 600
nix develop . --override-input blood-nix "path:/home/luxus/projects/blood-nix" --no-write-lock-file -c env BLOOD_DB=/tmp/blood-db-perf blood profile --bin target/shiv-blood-rel --alloc --heap-live -- --scene browse-brass --size 1440x810 --headless-render /tmp/perf-prof.png --frames 2
nix develop . --override-input blood-nix "path:/home/luxus/projects/blood-nix" --no-write-lock-file -c env BLOOD_DB=/tmp/blood-db-perf blood test blood/shiv_api/api_tests.blood blood/shiv_app/tests/core_app_tests.blood blood/shiv_app/tests/cache_tests.blood blood/shiv_core/core_tests.blood --release --show-output
```

## Side-by-side comparison

| Metric | DMM (`2.4.0`)* | Grimoire (`1.35.1`)* | Rust Shiv (`0.28–0.33.1`) | **Blood Shiv (`0.1.0`)** | Notes / Ratio |
| --- | --- | --- | --- | --- | --- |
| Stripped Linux ELF | `76 MB` pkg* | `163 MB` pkg* | `53.46 MB` (`0.33.1` local) / `45.95 MB` (`0.31.0`*) | **`8.91 MB`** (`8,908,760 B` w/ assets) / `4.79 MB` (pre-asset Wave 4) | **`6.0×` smaller** vs local `0.33.1` (`11.2×` code-only Wave 4) |
| Gzipped ELF (`gzip -9c`) | — | — | `23.72 MB` (`0.33.1` local) / `22.68 MB` (`0.31.0`*) | **`4.25 MB`** (`4,249,137 B` w/ assets) / `2.27 MB` (pre-asset Wave 4) | **`5.6×` smaller** vs local `0.33.1` (`10.4×` code-only Wave 4) |
| Nix runtime closure | `1.2 GiB`* | `1.6 GiB`* | `150.9 MiB` (`0.33.1` local, 41 paths) | **`~122.3 MiB`** (`117.7 MiB` `ldd` closure, 37 paths + `4.6 MiB` ELF) | `~19%` smaller than local `0.33.1`; `~10–13×` smaller than DMM/Grimoire |
| Cold CLI `--version` (5-run med) | — | — | `1.065 ms` (`0.33.1` local) | `2.041 ms` (`1.914–2.357 ms`) | `+0.98 ms` (`1.92×`); dynamic loader loads ~32 `.so`s vs Rust's 8 |
| Cold CLI `--help` (5-run med) | — | — | `0.981 ms` (`0.33.1` local) | `1.856 ms` (`1.821–1.886 ms`) | `+0.88 ms` (`1.89×`); same dynamic-link overhead |
| Steady-state PSS (render) | `836.2 MB` FG / `751.7 MB` BG* | `714.8 MB` FG / `593.9 MB` BG* | `139.1–189.7 MB`* | **`69.59–69.78 MiB`** (headless 600f)† | Not apples-to-apples (sample catalog, no live thumbs/Wayland surface) |
| Steady-state Anon / private heap | `658.4 MB` FG / `573.8 MB` BG* | `385.3 MB` FG / `278.3 MB` BG* | `70.2–117.0 MB`* | **`35.65–35.92 MiB`** (headless 600f)† | Flat within `0.27 MiB` across 600 frames |
| Threads (active render) | `103` BG* | `88` BG* | `15` FG / `11` BG* | **`6`** (headless 600f)† | Zero idle worker churn |
| 14k-mod search (`--release`) | — | — | `0.28–2.15 ms` (`0.31.0` UI probe)* / `450.8 µs` (`10k` query*) | **`0.021–0.024 ms`** (`21–24 µs`) | 36 B `ModRow` SoA `CatalogIndex.query_into` |

\* Historical numbers from [docs/perf-results.md](perf-results.md) (not re-measured in this session).
† Measured on Blood's headless GPU renderer (`--scene browse-brass --size 1440x810 --frames 600`) with sample data. Final `screenshot()` readback spikes `VmRSS` to `360.57 MiB` and `PSS` to `137.91 MiB` (`RssAnon` `40.42 MiB`).

## Blood binary & dynamic-linking breakdown

Wave 4 `target/shiv-blood-rel` and `target/shiv-blood-stripped` (before embedding the real Phase 6 repair history and 8-locale i18n tables) were **`4,785,496 B` (`4.56 MiB`)** (`text = 4,767,237 B`, `data = 14,960 B`, `bss = 547,989 B`). Post-Phase-6 `target/shiv-stripped` (bundling `5.6 MB` of `blood/shiv_repair/assets/` including `vdata-history.bin.lzma2`, `44 KB` of `blood/shiv_core/assets/`, and 10,407 lines of 8-locale i18n) is **`8,908,760 B` (`8.91 MB`)**, **`4,249,137 B` (`4.25 MB`)** gzipped — **`6.0×` smaller** than local Rust `shiv 0.33.1` (`53.46 MB`) and **`5.6×` smaller** gzipped (`23.72 MB`).

The ELF is `11.2×` smaller than `shiv 0.33.1` primarily because Blood dynamically links `libwgpu_native.so` (`9.3 MB`), `harfbuzz`, `fontconfig`, `freetype`, `libarchive` (pulling in `openssl-3.5.9` `9.0 MiB`, `zstd`, `xz`, `xml2`), `glib-2.90.1` (`15.8 MiB`), `wayland-client`, `xcb`, and `xkbcommon` (`21 MB` direct `.so` files via `du -shc`, `117.7 MiB` deduplicated transitive Nix store closure across 37 paths). Rust `shiv 0.33.1` statically links Rune/`wgpu`, fonts, and codecs into its `53.46 MB` ELF (`ldd` lists only 8 libraries).

## Headless GPU render & memory stability

`./target/shiv-blood-stripped --scene browse-brass --size 1440x810 --headless-render <png> --frames N` (warm GPU shader cache, 5-run median):

| Frames | Wall median (min–max) | Max RSS median (`time -v`) |
| --- | --- | --- |
| `1` | `289.08 ms` (`253.94–347.14 ms`) | `363.50 MiB` (`372,224 KiB`) |
| `2` | `245.67 ms` (`236.36–291.93 ms`) | `364.59 MiB` (`373,344 KiB`) |
| `60` | `427.88 ms` (`260.61–488.18 ms`) | `364.39 MiB` (`373,132 KiB`) |
| `240` | `1,010.63 ms` (`644.83–1,050.49 ms`) | `364.23 MiB` (`372,972 KiB`) |

Initial runs (outside the warm 5-run table): cold 2-frame run `0.40 s` (`425,744 KiB` max RSS); warm 60-frame run `0.26 s` (`0.10 s` user, `0.10 s` sys, `373,120 KiB` max RSS).

`/proc/<pid>/smaps_rollup` trace during a 600-frame run (`1,126.5 ms` wall, 22 samples at ~50 ms intervals):

- **Steady state (`t = 204.2 ms` → `1,023.4 ms`, 17 samples):** `VmRSS` `227.92–228.11 MiB`, `VmHWM` `228.11 MiB`, `RssAnon` `35.65–35.92 MiB`, `PSS` `69.59–69.78 MiB`, `Anonymous` `35.65–35.91 MiB`, `Threads = 6`.
- **PNG readback (`t = 1,076.2 ms`, `sh.screenshot()`):** `VmRSS` `360.57 MiB`, `VmHWM` `360.57 MiB`, `RssAnon` `40.42 MiB`, `PSS` `137.91 MiB`, `Anonymous` `40.05 MiB`, `Threads = 6`.

`blood profile --alloc --heap-live` (2-frame headless render, median of 6 + 1 warmup):

- **Wall / RSS:** `184.88 ms` / `364.2 MiB` instrumentation RSS
- **PMU:** `1.106B` insns, `375.60M` cycles, **IPC `2.95`**, `2.64M` br-miss, `5.36M` l1d, `116.2K` dtlb, `24.8%` frontend stalls (`FRONTEND_BOUND`)
- **Blood heap:** **`880` allocs**, **`6.4 MiB` peak** (`7,645.1 B/alloc`), **`4` buf-copies**, `15` runtime sites, `0` static relocs
- **Heap live at exit:** **`0` allocations, `0 B` leaked**

Top allocation sites are all inside `pkg/ui` frame/slab setup (`Shown.new` `912 KiB`, `FrameBuffers.new` `512 KiB`, `Decl.new` `456.9 KiB`, `authority.empty_frame` `336 + 192 + 192 KiB`, `ClipIndex.ensure` `256 KiB`).

## Backend micro-benchmarks (`--release`)

| Benchmark | Measured (`blood test --release`) | Notes |
| --- | --- | --- |
| `shiv_api`: 14k-mod `CatalogIndex.build` | `9.051 ms` (runs: `9,126`, `9,218`, `9,051 µs`) | Median `9.13 ms` |
| `shiv_api`: 14k-mod search (`"phantom blade"`) | `21 µs` (50 iters; 20-iter runs: `24`, `22`, `23 µs`) | Zero-churn `query_into` buffer reuse |
| `shiv_api`: 14k-mod `category + hero + MostLiked` | `22 µs` (50 iters) | Zero-churn `query_into` |
| `shiv_api`: 14k-mod `SortKey.Name` (all 14k rows) | `23.2 µs` (`23,204 ns`, 50 iters) | Copies all 14,000 `u32` indices into `buf` (not directly comparable to Rust's `776 ns` slice-only bench) |
| `shiv_app`: 14k-mod `"SHVC"` blob size | `7,112,932 B` (`6.78 MiB`) | Header + CRC32 payload |
| `shiv_app`: 14k-mod `"SHVC"` in-memory decode | `3.670 ms` (prior run: `3.480 ms`) | Full CRC32 verification + `ModDto` materialize |
| `shiv_app`: 14k-mod `"SHVC"` best warm disk load | `2.346 ms` (prior run: `2.352 ms`) | Warm OS page cache in `TempDir` |
| `shiv_core`: `plan_reorder` `move_mod/25` | `4.945 µs` (`4,945 ns`, 500 iters) | Pure in-memory plan (excludes disk rename/sidecar I/O measured in Rust's `159.4 µs` Criterion bench) |
| `shiv_core`: `plan_reorder` `move_mod/50` | `8.361 µs` (`8,361 ns`, 500 iters) | Pure in-memory plan (Rust full I/O: `311.1 µs`*) |
| `shiv_core`: `plan_reorder` `move_mod/99` | `17.791 µs` (`17,791 ns`, 500 iters) | Pure in-memory plan (Rust full I/O: `618.8 µs`*) |

## `@budget(max_heap_allocs: 0)` hot-path proofs

All 3 test suites pass in both dev and `--release` modes:

- `blood/shiv_api/api_tests.blood` (`zero_alloc_http_helpers`): `eq_ascii_ci`, `ascii_lower`, `is_ascii_control`, `has_control_or_ws`, `has_control`, `is_https`, `is_http`, `has_http_scheme`, `is_loopback_host`, `is_safe_basename`.
- `blood/shiv_app/tests/core_app_tests.blood` (`zero_alloc_app_helpers`): `fov_ratio`, `fov_degrees`, `fov_zoom_scale`, `fov_stock_box_ratio`, `fmt_size(.None)`, `fmt_bytes(0u64)`.
- `blood/shiv_core/core_tests.blood` (`zero_alloc_core_pak_helpers`): `parse_pak`, `shard_name`, `shard_search_path`, `is_live_addons_dir`.

## Remaining optimization opportunities

1. **Dynamic-link startup overhead (`+0.9 ms`):** Blood CLI startup (`--version`: `2.04 ms`, `--help`: `1.86 ms`) is `~1.9×` slower than Rust (`1.07 ms` / `0.98 ms`) because the dynamic linker loads ~32 shared libraries (including `libwgpu_native.so`, `libharfbuzz`, `libarchive`, `libcrypto.so.3`, `libglib-2.0`) before `main()` runs. Lazy `dlopen` or statically linking `libarchive` would trim CLI startup and shrink the Nix closure.
2. **Headless screenshot readback RSS spike (`+132.6 MiB`):** Steady-state GPU rendering stays flat at `228 MiB` `VmRSS` / `69.7 MiB` `PSS` / `35.8 MiB` `RssAnon`, then spikes to `360.6 MiB` `VmRSS` / `137.9 MiB` `PSS` inside `sh.screenshot()`.
3. **`blood/shiv_app/link_target.blood` byte scans:** Helpers such as `valid_slug`, `host_is`, and `strip_query_fragment` still call `std.bytes.of_str(s)` (allocating a `Vec<u8>`) instead of indexing `s.byte(i)` directly.
4. **Live Wayland + full 14k catalog `bench_compare.py` sweep:** Re-run once Wave 4 `worker_*.blood` wires live UI startup, catalog loading, thumbnails, and background idle measurements for an exact apples-to-apples comparison against [docs/perf-results.md](perf-results.md).
