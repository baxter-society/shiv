# Benchmarks

Side-by-side measurements of **Shiv**, **Deadlock Mod Manager (DMM)**, and **Grimoire** on the same Linux reference machine (**lea**), plus Shiv's scroll, search, and CI regression baselines. Older historical baselines live in [docs/perf-history.md](perf-history.md).

## 3-way comparison — lea, 2026-12-10

- **Hardware & OS:** AMD Ryzen 7 9800X3D (8 cores), 60 GiB RAM, NVIDIA GeForce RTX 4090 (driver `620.73.04`), NixOS Linux `7.4.0-rc5-cachyos`, Hyprland on Wayland (`1920x1080 @ 60 Hz`).
- **Versions tested:**
  - `shiv 0.21.0` (`/nix/store/...-shiv-0.21.0`, native Rust + Rune `wgpu`)
  - `deadlock-mod-manager 2.4.0-unstable-2026-12-09` (Tauri + WebKitGTK)
  - `grimoire 1.35.1-unstable-2026-11-30` (Electron `44.11.5`)
- **Method (`scripts/bench_compare.py`):** 3 runs per app using isolated temporary copies of each app's warm catalog cache (`XDG_CONFIG_HOME` / `XDG_CACHE_HOME` / `XDG_DATA_HOME`). Every app stays open — Shiv is **not** closed during background checks.
  - **Startup:** time from `exec` to mapped Wayland window (`hyprctl clients -j`).
  - **Foreground (20 s):** full process tree across all systemd scopes (including Electron's `app-grimoire-<pid>.scope` main process) summed from `/proc/<pid>/smaps_rollup` and `nvidia-smi`. Landing screens: Shiv on **Browse** (`13,811` mods, thumbnails loaded, NSFW blurred), DMM on **Dashboard**, Grimoire on **Installed**.
  - **Background (60 s):** Hyprland switches to another workspace while the app stays open; after a 5 s settle window, cgroup `cpu.stat` (`usage_usec`), `smaps_rollup`, and `nvidia-smi` VRAM are sampled over 60 s.

### Median results (3 runs)

| Metric | Deadlock Mod Manager (`2.4.0`) | Grimoire (`1.35.1`) | **Shiv (`0.21.0`)** |
| --- | --- | --- | --- |
| Startup to window mapped | `203.4 ms` (`184.1–221.7 ms`) | `528.6 ms` (`467.4–531.9 ms`) | **`44.2 ms`** (`25.5–44.3 ms`) |
| Startup + 20 s FG CPU time | `22.30 s` | `2.44 s` | **`0.90 s`** |
| Foreground RAM — PSS | `836.2 MB` | `714.8 MB` | **`175.4 MB`** |
| Foreground RAM — RSS | `1,133.1 MB` | `1,217.7 MB` | **`258.7 MB`** |
| Foreground private heap (`Anonymous`) | `658.4 MB` | `385.3 MB` | **`90.9 MB`** |
| Background RAM — PSS (60 s) | `751.7 MB` | `593.9 MB` | **`174.9 MB`** |
| Background RAM — RSS (60 s) | `1,048.7 MB` | `1,099.0 MB` | **`258.2 MB`** |
| Background private heap (60 s) | `573.8 MB` | `278.3 MB` | **`90.3 MB`** |
| Background CPU over 60 s | `3.622 s` (`6.04%` of 1 core) | `1.174 s` (`1.96%` of 1 core) | **`0.005 s`** (**`0.008%` of 1 core**) |
| GPU VRAM (FG / BG, RTX 4090) | `6 MiB` / `6 MiB` | `103 MiB` / `103 MiB` | **`65 MiB` / `49 MiB`** |
| Processes / threads (BG) | `3` / `103` | `8` / `88` | **`1` / `11`** |
| Installed package / Nix runtime closure | `76 MB` / `1.2 GiB` | `163 MB` / `1.6 GiB` | **`48 MB` / `148 MiB`** |

**Notes:**
- DMM's low GPU VRAM (`6 MiB`) reflects WebKitGTK falling back mostly to CPU rasterization on Linux/NVIDIA, which also explains its higher foreground (`22.3 s`) and background (`6.04%`) CPU usage.
- Shiv releases `16 MiB` of VRAM (`65 -> 49 MiB`) and retires 4 idle worker threads (`15 -> 11`) automatically when sitting in the background. Reducing idle RAM and background GPU footprint further remains an active goal.

## Shiv `v0.28.0` update — lea, 2026-12-11

Follow-up Shiv-only measurement on the same `lea` reference host after upgrading `anomalyco/rune` to `7415d795`, adding `GpuMemoryPolicy::MemoryUsage`, idle blink pause (`pause_blink`), `.on_rest(...)` off-screen/heavy-cache eviction, zero-copy `Arc<[u8]>` thumbnail sharing via `Pixels::from_shared`/`set_shared`, and `Gauge::heap` accounting:

| Metric | Shiv (`0.21.0`, 2026-12-10) | **Shiv (`0.28.0`, 2026-12-11)** | Change |
| --- | --- | --- | --- |
| Startup to window mapped | `44.2 ms` (`25.5–44.3 ms`) | `45.4 ms` (`25.1–46.2 ms`) | Parity |
| Startup + 20 s FG CPU time | `0.90 s` | `1.45 s` | Warm catalog/thumb paint |
| Foreground RAM — PSS | `175.4 MB` | `189.7 MB` | `+14.3 MB` |
| Foreground RAM — RSS | `258.7 MB` | `285.4 MB` | `+26.7 MB` |
| Foreground private heap (`Anonymous`) | `90.9 MB` | `117.0 MB` | `+26.1 MB` |
| Background RAM — PSS (60 s) | `174.9 MB` (`-0.5 MB` vs FG) | **`156.1 MB`** (**`-33.6 MB`** vs FG) | **`-18.8 MB`** |
| Background RAM — RSS (60 s) | `258.2 MB` | **`251.4 MB`** (`-34.0 MB` vs FG) | **`-6.8 MB`** |
| Background private heap (60 s) | `90.3 MB` | **`83.3 MB`** (`-33.7 MB` vs FG) | **`-7.0 MB`** |
| Background CPU over 60 s | `0.005 s` (`0.008%`) | **`0.005 s`** (**`0.008%` of 1 core**) | Parity |
| GPU VRAM (FG / BG, RTX 4090) | `65 MiB` / `49 MiB` | `85 MiB` / `63 MiB` (`-22 MiB` on rest) | Active `MemoryUsage` release |
| Threads (FG / BG) | `15` / `11` | `15` / `11` | Retire 4 idle workers |
| Stripped Linux ELF / gzipped | `43.6 MiB` / `25.0 MB` | `45.66 MiB` (`47.9 MB`) / `25.08 MiB` (`26.3 MB`) | Pre-1.0 binary |

### Linux allocator & startup A/B checks (`lea`, 2026-12-11)

- **Tuned glibc vs `mimalloc v0.1.52`:** tested `mimalloc` against Shiv's default Linux allocator (`std::alloc::System` + `mallopt(64 KiB, M_ARENA_MAX=2)` + Rune `trim_c_heap_at_rest`). `mimalloc` tightened 60 s scroll latency (`1.68 ms` p50, `2.58 ms` p99, `0` frames > 16 ms), but increased FG PSS by **`+62.0 MB`** (`251.7 MB`), BG PSS by **`+67.3 MB`** (`223.4 MB`), BG private heap by **`+70.1 MB`** (`153.4 MB`), and stripped ELF size by **`+169 KiB`** (`+52 KiB` gzipped). Kept tuned glibc.
- **`CpuFirst::Auto` vs `CpuFirst::Gpu`:** verified in Rune that both behave identically on hardware Vulkan adapters (`RTX 4090`), differing only on software adapters (`llvmpipe`/`WARP`). Kept default `CpuFirst::Auto`.

## Memory & lifecycle pass — lea, 2026-12-12

Back-to-back A/B on **lea** (`main` `73fefc2` vs `perf/memory-reclaim-and-guidelines`, `release-quick --features perf-diag`, warm `nvidia` shader cache + warm `14,044`-mod catalog, Hyprland workspace `9` focused for `FG` / `FG_REST` and switched away for `BG`):

- Changes measured: eliminated `cached.mods.clone()` in `boot.rs`, compacted `CatalogBundle` (`Arc<[ModDto]>`, sorted `id_order: Arc<[u32]>`, inline `ShortDate`, `RowMeta <= 40 B`, zero-copy `thumb_url_cow`), added `DESC_UTF8_ASCII_CASE` + `AsciiCiNeedle` in `shiv-api`, switched `ThumbPixels` to single raw-or-obscured NSFW residency + `retain_recent` + `drop_off_ui`, wired Rune `on_active_trim` / `rune::task::on_idle` / finite `EyeBlink` (`Resting` after 2 blinks), removed redundant card `clip_rounded` / zero-radius `clip_rounded(0.0)`, and added Windows `SegmentHeap` + off-UI heap compaction (Windows-only).

| Scenario & metric | `main` (`73fefc2`) | PR branch | Delta |
| --- | --- | --- | --- |
| Warm 304 `FG_ACTIVE` (8 s, 3-run median) — PSS / Anon | `171.4` / `97.2 MiB` | **`142.5` / `73.6 MiB`** | **`-28.9` / `-23.6 MiB`** |
| Warm 304 `FG_REST` (22 s focused, 3-run median) — PSS / Anon / VRAM | `161.6` / `87.6 MiB` / `98 MiB` | **`139.1` / `70.2 MiB` / `74 MiB`** | **`-22.5` / `-17.4 MiB` / `-24 MiB`** |
| Warm 304 `BG` (34 s, 3-run median) — PSS / Anon / `VmHWM` | `159.9` / `85.9` / `324.1 MiB` | **`139.6` / `70.7` / `256.6 MiB`** | **`-20.3` / `-15.2` / `-67.5 MiB`** |
| Warm HTTP 200 `FG_ACTIVE` (8 s, 2-run mean) — PSS / Anon | `193.6` / `119.4 MiB` | **`143.8` / `74.9 MiB`** | **`-49.8` / `-44.5 MiB`** |
| Warm HTTP 200 `BG` (20 s, 2-run mean) — PSS / Anon / `VmHWM` | `161.3` / `87.2` / `342.2 MiB` | **`140.7` / `71.9` / `257.8 MiB`** | **`-20.6` / `-15.3` / `-84.4 MiB`** |
| 4 s catalog scroll (`SHIV_SCROLL_SECS=4`, `120 Hz`) | `2.87 ms` p50, `6.42 ms` p99, `1` >16 ms | **`2.64 ms` p50, `5.17 ms` p99, `0` >16 ms** | `-0.23 ms` p50, `0` jank |
| `catalog_index_search_nonascii/10000` (`--quick`) | ~`495 µs` | `520.3 µs` | Within noise (`~+5%`) |

## Catalog parse, query & hot-path pass — lea, 2026-12-13

Back-to-back A/B on **lea** (`origin/main` `64812ed` vs `perf/audit-catalog-ui-hot-paths`, `--release`, warm `14,058`-mod catalog, Hyprland Wayland `72 Hz` output):

- Changes measured: single-pass chunked streaming parser + non-generic `parse_catalog_dyn` & zero-alloc `is_donation_url` (`dto.rs`), `u128` unigram + ASCII alpha-bigram `CatalogIndex` prefilter + 8-byte `name_sort_prefix` + ASCII-fast `cmp_ignore_case` (`query.rs`), bounds-check-free `thumbs` Lanczos inner loops (`shiv-app`), single-stat `read_regular_bytes_limited_into` & reused `sidecar`/`addons` buffers (`shiv-core`), zero-alloc `taxonomy` normalization, lazy `Popover` triggers/sorts, `updatable_count` scalar, and fixed-stack `Client` conditional header.
- Warm Shiv-only 3-run median on `perf/audit-catalog-ui-hot-paths` (`scripts/bench_compare.py --apps shiv --mode warm --runs 3 --fg-secs 20 --bg-secs 60`): `44.8 ms` window mapped, `186.3 MB` FG PSS (`264.7 MB` RSS), `187.0 MB` BG PSS (`265.4 MB` RSS), `55 MiB` VRAM (FG & BG), `0.011 s` (`0.018%`) BG CPU over 60 s.

| Benchmark / probe | `main` (`64812ed`) | PR branch | Delta |
| --- | --- | --- | --- |
| `catalog/list_mods/10000` | `15.856 ms` (`469.03 MiB/s`) | **`13.114 ms` (`567.09 MiB/s`)** | **`-17.29%`** |
| `query/query_indices_search/10000` | `567.29 µs` | **`450.77 µs`** | **`-20.26%`** |
| `query/query_indices_sort_name/10000` | `2.5601 ms` | **`1.6232 ms`** | **`-36.60%`** |
| `query/catalog_index_search_nonascii/10000` | `488.12 µs` | **`125.69 µs`** | **`-74.28%`** |
| `query/catalog_index_sort_name/10000` | `753.74 ns` | `776.03 ns` | `+2.98%` (`+22 ns`) |
| `reorder/move_mod/{25, 50, 99}` | `165.32 / 327.41 / 653.23 µs` | **`159.35 / 311.11 / 618.81 µs`** | **`-4.01%` / `-4.99%` / `-5.27%`** |
| `reorder/set_pak/{25, 50, 99}` | `214.26 / 422.47 / 836.11 µs` | **`196.20 / 385.22 / 765.44 µs`** | **`-8.47%` / `-8.82%` / `-8.45%`** |
| `reorder/group/{100, 500, 1000}` | `192.12 µs / 988.62 µs / 1.9857 ms` | **`148.06 µs / 862.91 µs / 1.7947 ms`** | **`-23.03%` / `-12.72%` / `-9.62%`** |
| Search probe (`hazeskinmod`) refresh / frame p50 / max | `483–3119 µs` / `656 µs` / `32.23 ms` (`1` >16 ms) | **`282–2152 µs` / `664 µs` / `6.09 ms` (`0` >16 ms)** | **`0` jank, `-81%` max** |
| 60 s scroll (`72 Hz`, `4,374` vs `4,894` frames) | `1.15 ms` p50, `1.80 ms` p99, `6` >16 ms (`1` encode) | **`1.16 ms` p50, `1.81 ms` p99, `2` >16 ms (`0` encode)** | **`-4` >16 ms frames** |
| Stripped Linux ELF / gzipped | `44.86 MiB` (`47,036,792 B`) / `22.00 MiB` (`23,066,757 B`) | **`43.82 MiB` (`45,951,400 B`) / `21.63 MiB` (`22,681,010 B`)** | **`-1,085,392 B` (`-2.31%`)** |

## Shiv scroll, search, and CI baselines

Internal probes on `lea` (72 Hz Wayland output, isolated `14,058`-mod warm catalog, enforced by CI Criterion + allocation gates):

| Probe | Measured on `lea` | Gate |
| --- | --- | --- |
| 60 s full-catalog scroll (72 Hz, 4,894 frames) | `1.16 ms` p50, `1.69 ms` p95, `1.81 ms` p99 (`2` frames > 16 ms, `0` encode > 16 ms) | `< 16 ms` steady-state budget |
| Search keystroke rebuild (`hazeskinmod`, 78 frames) | `0.28–2.15 ms` per refresh, `0.66 ms` frame p50, `6.09 ms` max, `0` frames > 16 ms | `< 16 ms` per keystroke |
| Criterion `reorder` (`move_mod/25`, `/99`, `group/1000`, `/dev/shm`) | `159.4 µs` / `618.8 µs` / `1.79 ms` | `> 25%` regression gate |
| Criterion `catalog` (`list_mods/10000`, `query_search/10000`, `sort_name/10000`) | `13.11 ms` (`567.09 MiB/s`) / `450.8 µs` / `776.0 ns` | `> 25%` regression gate |
| Allocation ceilings (`alloc_ceilings`, `interchange_import_peak`) | All 4 ceiling checks green | Hard ceiling assertions |
| Stripped Linux ELF binary | `43.82 MiB` (`45,951,400 B`, `22,681,010 B` gzipped) | Dependency budget checked in CI |

CI (`.github/workflows/ci.yml`) runs same-runner Criterion A/B benchmarks (`reorder` and `catalog` on `tmpfs`), allocation ceiling tests (`alloc_ceilings`, `interchange_import_peak`), and dependency budget checks (`scripts/check_dep_budget.py`), failing closed on missing logs or `>25%` regressions.

## Reproducing locally

```sh
# 3-way Linux/Wayland comparison (requires shiv, deadlock-mod-manager, grimoire on PATH)
python3 scripts/bench_compare.py --mode warm --runs 3 --fg-secs 20 --bg-secs 60

# Shiv frame/search probes & CI benches
cargo test --locked -p shiv-core --test alloc_ceilings --test interchange_import_peak
TMPDIR=/dev/shm cargo bench --locked -p shiv-core --bench reorder -- --warm-up-time 2 --measurement-time 2
TMPDIR=/dev/shm cargo bench --locked -p shiv-api --bench catalog -- --warm-up-time 2 --measurement-time 2
SHIV_FRAME_PROBE=verbose SHIV_SCROLL_SECS=60 ./target/release/shiv
SHIV_FRAME_PROBE=1 SHIV_SEARCH_PROBE=hazeskinmod ./target/release/shiv
```
