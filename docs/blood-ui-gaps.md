# Blood Rewrite Ledger and `pkg/ui` Platform Gaps

Live status of **Shiv**'s rewrite to **Blood `v0.0.29`** (`store vintage #0a10e4f8`,
compiler `#60aab0c7`, upstream tag `e81cbcb1b714fe58b5f7105029795fb684385674`)
with `grisetio/blood-nix` **`5c5108d`** (`5c5108debc7a5a2be5c2e363344d3071f0c2d843`,
providing `blood` `0.0.29`, in-process `libLLVM` native builds, and Linux `perf` in `mkDevShell` alongside Shiv's active Linux EGL 1.5 / GLES 3.0 renderer).

> [!NOTE]
> This document supersedes the earlier pre-implementation audit
> `docs/blood-rewrite-gaps.md` (which targeted Blood `v0.0.19` → `e616a21d`).
> All Wave 1 numbers and findings below are verified against the merged commits
> on `feat/blood-rewrite`.

## Pins and toolchain

- **Workspace toolchain:** `workspace.blood` specifies `toolchain: "0.0.29"`.
- **Nix flake:** `flake.nix` pins `github:grisetio/blood-nix/5c5108debc7a5a2be5c2e363344d3071f0c2d843`
  (`blood 0.0.29 #60aab0c7`, `store vintage #0a10e4f8`). On Linux, `runtimeDeps`
  links system graphics/platform libs (`fontconfig`, `freetype`, `harfbuzz`,
  `libxcb`, `libxkbcommon`, `wayland`, `zstd`, `zlib`, `libarchive`, `dbus.lib`,
  `libglvnd`) for Shiv's EGL 1.5 / GLES 3.0 renderer (`gles_linux.c`, replacing
  `wgpu_linux.c` / `libwgpu_native.so`).
- **Toolchain trap:** Host `PATH` may carry Blood `0.0.22`; run every `blood`,
  `just`, and build command inside `nix develop`.
- **Vendored `pkg/*`:** 26 workspace packages under `pkg/` (`abi`, `color`,
  `fuzzy`, `gpu`, `html`, `http`, `http.tls`, `image`, `log`, `lz4`, `motion`,
  `schedule`, `semver`, `time`, `tls`, `tls.io`, `ui`, `ui.app`, `ui.authority`,
  `ui.doc`, `ui.handoff`, `ui.render_plan`, `ui.tokens`, `verify`, `xz`, `zip`),
  synced to **`v0.0.29`** (`pkg/ui/inbox` and `pkg/log/otlp` removed upstream in `v0.0.26`).

## Wave Progress Ledger

| Wave / Package | Commit | Status | Tests / Verification | Key Notes |
|---|---|---|---|---|
| **Wave 1: `kv_parser`** (`blood/kv_parser`) | `9a9a1f3` (merged `9131e1c`) | **done** | `27/27` pass; `blood check` ok; `blood lint` 0 err / 0 warn (1 style advisory `bool_param_flag`) | Pure Blood (`caps: []`), zero FFI. 1024 B default token limit, comment/order-preserving serializer, Valve conditions, diff engine, `gameinfo.gi` helpers. |
| **Wave 1: `vpk_parser`** (`blood/vpk_parser`) | `9a9a1f3` (merged `9131e1c`) | **done** | `8/8` pass; `blood check` ok; `blood lint` 0 findings | Pure Blood (`caps: [.Fs]`), zero FFI. Uses `std.hash.crc32`, `std.hash.Xxh64`, `std.crypto.Sha256`. |
| **Wave 1: `source2`** (`blood/source2`) | `9a9a1f3` (merged `9131e1c`) | **done** | `8/8` pass; `blood check` ok; `blood lint` 0 err / 0 warn (12 style advisories) | **Pure Blood, zero FFI!** Uses `std.compress.zstd` (`decompress` + `scan_frame` prefix for trailing `0xFFEEDD00`), `std.hash.crc32`, and `pkg/lz4` (`decompress_block_slice_at`). Covers shipped `default-features = false` subset (`Resource`, KV3 v1–v5, `pack_directory`, `material_repair`, `resource_id`, `hide_draw_calls`, `audio` MP3 params, `preview_report`, `VpkArchive`). |
| **Wave 1: `shiv_platform`** (`blood/shiv_platform`) + Wayland DnD | `0e14084` (merged `74a3778`, `934ec64`) | **done** | `11/11` pass; `blood check` ok; `blood lint` 0 findings; `clang -Wall -Wextra -Werror` clean | C FFI shim (`libarchive`, `zlib`, `posix_spawnp`, `AF_UNIX`, `FICLONE` `reflink_or_copy`, `write_atomic`, `malloc_trim_zero`, `/proc/self/smaps_rollup` stats, Omarchy theme reader). Dependents must declare `allow_ffi: true` on `Dep { name: "shiv_platform" }`. (Original `platform_shim.c` split into `platform_shim.c` + `platform_ipc_fs.c`, both `<= 1,500` lines.) |
| **Wave 1: `shiv_api`** (`blood/shiv_api`) | `7fb60e9` | **done** | `15/15` pass (`--release`); `blood check` ok; `blood lint` 0 findings | Pure Blood, zero FFI. Bounded HTTP/TLS wrapper, streaming catalog JSON parser, **36 B `ModRow` SoA `CatalogIndex`** (14,000-mod search **`0.021–0.032 ms`** avg in `--release`, 6–10× faster than `0.2 ms` target), GameBanana, native `dmm-source` registries, GitHub Releases, Minisign (`std.crypto.ed25519` + `std.crypto.blake2b`) + raw Ed25519 + SHA-256, Deadlock assets, Deadlocker, crosshair codes. |
| **Wave 2: `shiv_core`** (`blood/shiv_core`) | merged | **done** | Full parity: `pak_slot`, `InstallGuard`/`InstallPermit`, multi-shard `sidecar` reorder preview, `sync_shard_mounts`, `launch_options`, `crosshair`, `activity.json`, Vault/profiles, `mp1:`, Interchange v1, CompLock, ConVars. |
| **Wave 2: `shiv_repair`** (`blood/shiv_repair`) | merged | **done** | All 10 parity modules wired into `localization_overlay.blood` & `api.blood`; bundled/synced `vdata-history.bin.lzma2`, sidecar grouping, `InstallGuard`, rollback, `ReviewRequired`, `observed-history.bin`. |
| **Wave 2: `shiv_app`** (`blood/shiv_app`) | merged | **done** | CLI, logging, `PackStore`, `BuilderBridge` HTTP server loop, Discord `RpcRunner`, thumbnails, `game_locator`, `UpdateTarget`. |
| **Wave 3: `shiv_ui`** (`blood/shiv_ui`) | merged | **done** | Native `pkg/ui` GPU shell, 53 themes, 8-locale i18n, full Rust `v0.34.0` screen & worker parity, zero-stub `workers/*.blood`, headless `ui.Scene` + `--headless-render` screenshots. |
| **Wave 4: `shiv_tool` & `perf-bench`** | merged | **done** | Blood-native `guards` CLI (`0 errors, 0 debt`), `platform_shim.c` split (`1,236` lines `<= 1,500`), Blood vs Rust/DMM/Grimoire measurements recorded in `docs/perf-results-blood.md`. |

## Blood `v0.0.29` Sync & Adopted Improvements

### `pkg/ui/linux` ported commits
- **`#13545` (`37b5f419`):** Wayland fractional scaling (`wp_viewporter` + `wp_fractional_scale_v1`) and v6 preferred buffer scale across `pkg/ui/linux/{third_party/*,protocols_linux.c,shell_linux.h,shell_linux.c,wayland_linux.c}`, merged cleanly with Shiv's `wl_shm` CPU-boot, blur-snapshot, and Wayland DnD (`blood_linux_drain_file_drops`) patches.
- **`#13168` (`cc3e7773`):** aligned 200% document scale cap (`UI_SCALE_MAX_MILLI` `1600 -> 2000`, `UI_SCALE_PANEL_MAX_MILLI = 1600`), tiled/maximized Wayland geometry clamping, X11 DPI updates, and `ui_gpu_resize_px` implemented in `pkg/ui/linux/gles_linux.c`.
- **`#13225` (`23f2d2d1`) & `#13393` (`e1c5127e`):** Linux color emoji fallback with lazily allocated `UI_COLOR_ATLAS_DIM` BGRA8 glyph atlas (`GL_TEXTURE_SWIZZLE_R/B` zero-copy upload), `UI_GLES_COLOR_GLYPH_FS_BODY` in `gles_shaders.h` (bumping `gles-progs-v2.bin` → `gles-progs-v3.bin` / `SGPC_VERSION 3u`), and bounded emoji span scan + `FT_LOAD_COLOR` width measurement in `gles_text_measure.c`.
- **`#12289` (`6b04de65`):** snapped-glyph vertical clip coverage in `text_linux.c`.
- **`#12611` (`17a49c91`) & `#12913` (`8cff747c`):** `blood_ui_set_traffic_light_inset` / `blood_ui_titlebar_insets` Linux stubs and headless frame-clock fix in `shell_linux.c`.

### Adopted Blood `v0.0.29` improvements
- **Native raw LZMA2 decoding (`#13497`, `#13246`):** deleted `wrap_raw_lzma2_as_xz` and `push_vli` (70 lines) in `blood/shiv_repair/vdata_history.blood` and switched `decode_packed_lzma2` directly to `xz.decode_lzma2_raw` (`single_stream: true`, exact `raw_len` check).
- **`pkg/lz4` API consolidation (`#13033`):** migrated `blood/source2/kv3_reader.blood` (`decompress_block_slice_at` → `decompress_block_slice`) and `blood/source2/source2_tests.blood` (`compress_block_with_dict` → `compress_block(..., dict: ...)`).
- **Compile-time `@sealed` hardening (`#12672`):** annotated `InstallPermit` and `InstallGuard` in `blood/shiv_core/install_guard.blood`.
- **Per-target `Ffi.links` (`#12371`):** migrated `blood/shiv_platform/package.blood` and `pkg/ui/package.blood` from legacy `common`/`macos`/`linux`/`windows` fields to `links: [...]`.
- **Toolchain & CI parity:** bumped `blood-nix` to `5c5108d` (v0.10.0, Blood `v0.0.29`, in-process `libLLVM` native builds, Linux `perf`) and updated `.github/workflows/{blood-ci,pr-preview,api-contract}.yml` SHA-256 digests.
- **Automatic `v0.0.29` compiler, stdlib & package wins:** scoped `check`/`test`/`build` store heads (`#13072`, `#13233`, `#13370`), close-cache v16, constant string handles & defaulted-struct bulk init (`#13333`, `#13328`), HTTP IPv6 + pooled TLS retry keepalive + zero-copy first chunk (`#13344`, `#13124`, `#13149`), and `zip.Options.validate_paths` defaulting to `true` on read (`#13542`).

### Evaluated & intentionally deferred (`v0.0.29`)
- **`pkg/tls/awslc` & `pkg/crypto/awslc` (`#12067`, `#13352`):** excluded from vendored `pkg/tls/`; `Ffi.archives` fetches static archives over HTTPS at build/test time, conflicting with `BLOOD_OFFLINE=1` in Nix `buildBloodPackage`. Keeping `tls.Unaudited`.
- **Unchanged Linux `pkg/ui` items:** Wayland horizontal scroll, AT-SPI2 (`UI_LINUX_A11Y_ENABLED == 0`), `pkg/ui/desktop` Linux stub, `pkg/http` Brotli (`br`), and non-shareable `std.sys.Host` (`std.sys.EnvSys` / `std.sys.TtySys`).

## Blood `v0.0.28` Sync & Adopted Improvements

### `pkg/ui/linux` ported commits
- **`#12326` (`c816a996`):** smooth discrete mouse-wheel scrolling across `pkg/motion/wheel.blood`, `pkg/ui/ui_host_abi.h` (`UI_WHEEL_NOTCH` / `UI_WHEEL_PAGE`), `pkg/ui/window/core.blood`, `pkg/ui/routing/{ephemera,overscroll}.blood`, `pkg/ui/step.blood`, and surgical Linux patches in `pkg/ui/linux/{shell_linux.h,wayland_linux.c,x11_linux.c}` (`axis_discrete_y`, `120 pt/notch`, `UI_WHEEL_NOTCH` / `UI_WHEEL_PRECISE`).

### Adopted Blood `v0.0.28` improvements
- **Browse wheel step calibration (`#12326`):** `blood/shiv_ui/browse_view.blood` scales `wheel_scroll_step` by `120.0` for discrete wheels (`precise: false`) and `40.0` for precise trackpads (`precise: true`) so notched Linux mice advance 1 row per detent instead of 3; covered by discrete-notch and `MotionPref.Full` `WheelEase` tests in `blood/shiv_ui/tests/live_fixes_tests.blood`.
- **Unicode punctuation word boundaries (`#12455`):** synced `pkg/ui/text/edit_core.blood` and `edit_core_tests.blood`.
- **`banned_knob_name` cleanup (`#12433`):** renamed `ModCardCtx` → `ModCardContext`, `browse_card_ctx` → `browse_card_context`, and `Kv3ReadCtx` → `Kv3ReadContext`.
- **Toolchain & CI parity:** bumped `blood-nix` to `0696399` (adds Linux `perf` in `mkDevShell`) and synced stale `.github/workflows/api-contract.yml` (`0.0.25` → `0.0.28`).
- **Automatic `v0.0.28` compiler, stdlib & package wins:** `std.f32.pow` plain-`f64` fast path (`#12298`), signed refinement ranges & switch-arm narrowing (`#12510`), `std.Unsafe` beside sibling providers (`#12323`), stricter `std.ffi` typed pointer origin checks (`#12333`), seeded `verify` VM fiber scheduler (`#12483`), `store_v2` compaction & test-selection speedups (`#12426`, `#12427`, `#11968`), `std.mime` `.glb`/`.gltf` (`#12498`).

### Evaluated & intentionally deferred (`v0.0.28`)
- **`pkg/tls/awslc` & `pkg/crypto/awslc` (`#12067`):** replaces `pkg/*/openssl` upstream with `Ffi.archives` static archives, which fetch over HTTPS at build/test time and conflict with `BLOOD_OFFLINE=1` in Nix `buildBloodPackage`; `tls.awslc` also remains unaudited TLS 1.3-only without session resumption or automatic AEAD key rotation. Keeping `tls.Unaudited`.
- **Unchanged Linux `pkg/ui` items:** Wayland horizontal scroll, AT-SPI2 (`UI_LINUX_A11Y_ENABLED == 0`), `pkg/ui/desktop` Linux stub, `pkg/http` Brotli (`br`), and non-shareable `std.sys.Host` (`std.sys.EnvSys` / `std.sys.TtySys`).

## Blood `v0.0.27` Sync & Adopted Improvements

### `pkg/ui/linux` ported commits
- **`#11714` (`bb133d9a`):** `pkg/ui/linux/gles_linux.c` raised `MAX_IMAGES` from `256` to `UI_MAX_IMAGES` (`1024u`, matching `pkg/ui/ui_host_abi.h` and `wgpu_linux.c`).
- **`#11225` (`0f0b6372`):** `pkg/ui/linux/shell_linux.c` added `blood_ui_show_alert(...)` stub (returning `0uLL`) in both `#if UI_LINUX_HAS_SHELL` and `#else` blocks.

### Adopted Blood `v0.0.27` optimizations
- **SIMD streaming image resampler (`#11166`):** deleted the 95-line scalar `f64` resampler (`AxisTap`, `build_triangle_taps`, `resize_rgba_region` with 16.6 MiB `Vec<f64>`) in `blood/shiv_app/thumbs.blood`; migrated `crop_resize_rgba`, `decode_thumbnail`, and `obscure_rgba` to `pkg/image`'s `image.resample_region` / `image.resample` (`.Bilinear`, zero-copy `move img` ownership) and updated `upload_crosshair_pair` in `blood/shiv_ui/assets.blood`.
- **Explicit `tls.Tls` (`#12111`, `#12131`, `#12139`) + pooled `http.Client.Reactor` (`#11212`) + shared `http.HostCache`:** migrated `blood/shiv_api/http.blood` and all 29 network functions to `needs { http.Client }` with defense-in-depth `if !allow_http && !is_https(current)` checks, true 16 KiB streaming in `http_download_stream` (no full-body RAM buffering), `http.Client.Decompress(max_bytes)` only on buffered JSON/GET/POST, fail-closed `shiv_http_reactor_config(allow_http, allow_private_ips)`, shared refcounted `http.HostCache` (60 s TTL) across `shiv-core` + `shiv-media-0/1` with per-worker long-lived `Client.Reactor` + `tls.Unaudited`, `http.HostLookup.Cached(60s)` for CLI & `prepare-scene-cache` (`std.sys.IoError` handled cleanly), and hermetic `http.Client.Stub` tests.
- **`UI_MAX_IMAGES` `256 -> 1024` (`#11714`)** across `pkg/ui/ui_host_abi.h` and `pkg/ui/linux/gles_linux.c`.
- **Bulk byte copies & zero-alloc ASCII helpers:** `catalog_cache.blood` (`SHVC`) switched byte loops to `push_bytes` / `push_u64_le`; `shiv_app/util.blood` switched to zero-copy `[u8]` views, `std.bytes.load_u64_le`, and `std.enc.hex_digit_lower`; `cli_runner.blood` switched `mod_matches_partial` to zero-alloc `find_ascii_ci` (guarded by `@budget(max_heap_allocs: 0)` in `core_app_tests.blood`); `settings_state.blood` uses `std.text.ascii_lower`.
- **Automatic `v0.0.27` compiler & package wins:** 2/4-shard Release tiers (`#12107`), bulk-copy constant `Vec` (`#12030`), `std.f64.{expm1,sinh,cosh,tanh}` (`#12237`), `ui.Scene.start_tracks` static skip (`#11123`), shared field glyph stops (`#11679`), `Scroll`/`List` `border_w` inset (`#12182`), `tls` P-384 ECDHE (`#4851`), `pkg/motion` small-`t` spring (`#12043`), `pkg/fuzzy` 1-alloc decode (`#12021`).

### Blood `v0.0.27` `Thread.spawn` layer rule
- `v0.0.27` enforces both `worker_violation` (no stateful/cleanup layer such as `tls.Unaudited`, `http.HostLookup.Cached`, `http.Client.Reactor`, or `http.Client.Stub` may sit outside `std.sys.Thread.spawn`) and Law S1 (non-entry functions may provide those layers only when holding all capability-bearing services in `needs`). Shiv therefore passes stateless `shareable` layers (`std.sys.*`, `std.tasks.PoolTasks`, `shiv_platform.PlatformSys`) plus a shared `std.sync.Shared`-backed `http.HostCache` across `Thread.spawn`, and mounts `tls.Unaudited`, `http.DnsLookup`, `http.HostLookup.FromCache(host_cache)`, and `http.Client.Reactor(...)` inside `core_worker_entry` and `media_worker_entry`.

### Evaluated & intentionally deferred (`v0.0.27`)
- **`pkg/tls/openssl`:** Linux-only, still TLS 1.3-only, no session resumption or AEAD key rotation, adds `libssl`/`libcrypto` FFI dep. Keeping `tls.Unaudited` keeps the swap to a future audited backend a 2-line root change.
- **`ui.Window.show_alert` (`#11225`):** macOS-only native `NSAlert`; Linux/Windows stubs return `0`.
- **`pkg/text/font` (`#3534`):** outlines/metrics only, no HarfBuzz shaping.
- **`std.compress.zstd.compress_options_with_scratch_into` (`#11634`):** Shiv only decompresses zstd in production.
- **`std.Box` linear (`#10984`), `std.path.anchor_in` (`#11790`), `ui.doc.LengthLimit` (`#11194`):** no immediate win over existing Shiv primitives.
- **`std.sys.Host` `fork`:** `std.sys.EnvSys` and `std.sys.TtySys` remain non-shareable in `v0.0.27`; Shiv continues using `std.sys.Thread.spawn` + `Env.Fixed`.
- **Unchanged Linux `pkg/ui` items:** Wayland horizontal scroll, AT-SPI2 (`UI_LINUX_A11Y_ENABLED == 0`), `pkg/ui/desktop` Linux stub, and `pkg/http` Brotli (`br`).

## Blood `v0.0.26` Sync & Adopted Improvements

### `pkg/ui/linux` ported commits
- **`#5429`** drop-shadow interior mask.
- **`#5680`** `frag_pt`, `sharp_fill_cov`, and half-open clip seams, with the `gles-progs-v2.bin` shader cache version bump.
- **`#7327`** `hb_linux.h` fixed-width `liga`/`clig` disable.
- **`#7513`** `fc_linux.h` monospace / PostScript font resolution.
- **`#5318`** 64-line wrap cap removal.
- **`#7401`** `Font.line_height` pitch.
- **`#7259`** `1/64 pt` `size_milli` scaling in `gles_text_measure.c`.
- **`#7161`** tabs / CR / CRLF handling.
- **`#10377` / `#7341`** Wayland clipboard fixes.
- **`#6076` / `#5681`** keyboard chord fixes.
- **`#6622`** silent `--headless-render`.
- **`UI_LINUX_HAS_WAYLAND_PROTO`** build guard.

### Adopted Blood `v0.0.26` wins
- SIMD scaled JPEG thumbnail decode (`#7271`).
- Cross-platform pure-Blood `std.mem.trim_heap()` (`#7469`).
- `Package.windows` `.ico` / `VERSIONINFO` metadata (`#9363`).
- `View.describe_label` (`#8572`).
- Dropped redundant `batches:` manifest field (`#8907`).
- `std.text` ASCII helper deduplication.

### Evaluated & intentionally deferred
- **`pkg/tls/openssl` (`#9798`):** Linux-only, still TLS 1.3-only, adds an OpenSSL FFI/link dependency, and is not auto-wired into `http.ClientFetch`.
- **`pkg/brotli`:** `pkg/http` `Client.Decompress` still defers `br`.
- **`std.sys.Host` `fork`:** `std.sys.EnvSys` and `std.sys.TtySys` remain non-shareable in `v0.0.26`–`v0.0.27` (see `worker_violation` below).
- **`Scene.shift_list` (`#8475`):** applies to `Kind.List`; Shiv currently uses windowed `v.col`/`v.row_rev`.
- **Wayland horizontal scroll, AT-SPI2, and Linux `pkg/ui/desktop`:** tracked in Remaining Linux `pkg/ui` Items below.

### Blood `v0.0.26` `worker_violation` on `std.sys.Host`
- `shiv_platform.PlatformSys` is already `pub shareable extern service`, and `run_live_window` / `run_worker_loop` check cleanly, **but `shiv_ui.main` is rejected on Blood `v0.0.26` (`std.sys.EnvSys` and `std.sys.TtySys` remain non-shareable) when spawning `scope { fork { run_worker_loop(...) } }`**:
  ```
  [access] rejected worker_violation: the worker reaches an 'extern service' not declared 'shareable':
  mark the foreign binding 'shareable extern service' only if its C functions are thread-safe,
  or call it outside the fork (shiv_ui:shiv_ui.main) at blood/shiv_ui/main.blood:230:17 (expr 181)
  ```
  `run_live_window` therefore executes bounded per-tick command slices + non-blocking IPC / `BuilderBridge` / Discord RPC polling cooperatively outside `fork`, while keeping `run_worker_loop` and `make_worker_channels` ready for instant adoption once `std.sys.Host` marks its underlying stdlib `extern service`s `shareable`.

**Wave 1 totals:** `69/69` tests passing (`27 kv_parser + 8 vpk_parser + 8 source2 + 11 shiv_platform + 15 shiv_api`).

## Important Runtime Findings

### `pkg/tls` and `pkg/http` (discovered in Wave 1 `shiv_api`)
- **`pkg/tls` is TLS 1.3 only** — no TLS 1.2 fallback, no session resumption, no 0-RTT, no client certificate auth, no OCSP/CRL, and unaudited pre-alpha status. Trust roots come from `std.sys.TlsRoots` (`caps: [.Fs]`). Verify against every production endpoint (Deadlock Mods API, GameBanana, GitHub Releases/Pages, `deadlock-api.com`) during live integration testing.
- **`pkg/http` streaming byte limit:** `http.Client.Live` / `Client.Reactor` does **not** enforce `ClientRequest.max_response_bytes` during streaming `open`. `blood/shiv_api/http.blood` compensates by enforcing explicit byte ceilings on every buffered and streaming read loop (`append_bounded`) and failing closed.
- **`Accept-Encoding`:** `http.Client.Decompress` supports `gzip`, `deflate`, and `zstd` (no `br` yet).
- **Caller capabilities:** live HTTP functions require `needs { std.sys.Net, std.sys.Dns, std.sys.Clock, std.sys.Poll, std.sys.Random, std.sys.TlsRoots }`.

### Pure-Blood codecs eliminate planned FFI
- Contrary to the earlier `v0.0.19` gap audit, Blood's stdlib (since `v0.0.24`) includes pure-Blood **`std.compress.zstd`** (`decompress`, `decompress_into`, `decompress_with_dict`, `compress`, `scan_frame`) and **`std.hash.crc32`**, so `blood/source2` needed **zero C FFI** (no `libzstd` wrapper, no `allow_ffi: true` on dependents).
- Archive extraction (`.zip`/`.7z`/`.rar`/`.rar5`/`.tar`) and raw-DEFLATE still use `libarchive` + `zlib` inside `blood/shiv_platform/platform_shim.c`.

## Local `pkg/*` Patches

- **`pkg/ui/linux/{gles_linux.c,gles_shaders.h,gles_prog_cache.h,gles_thumb_atlas.h,gles_text_measure.c}`** (replaces `wgpu_linux.c` / `libwgpu_native.so` on Linux): zero-link-dep `dlopen` EGL 1.5 + GLES 3.0 renderer (`libEGL.so.1`, `libGLESv2.so.2`, `libwayland-egl.so.1`), GLSL ES 3.00 port of all 6 `shaders.wgsl.inc` passes using instanced vertex attributes (`unpackHalf2x16`) and `GL_RGBA32F` clip texture, `glProgramBinary` disk cache (`SGPC` in `$XDG_CACHE_HOME/shiv/gles-progs-v2.bin` + `glReleaseShaderCompiler()`, avoiding NVIDIA's ~54 MB unfreeable GLSL compiler heap on warm starts), packed `1920×1080` (`4×4 = 16` tiles of `480×270`, up to `8` pages) `GL_SRGB8_ALPHA8` thumbnail atlas (`gles_thumb_atlas.h`, half-texel inset UVs, auto-deleted when empty), linear-light sRGB blending (including a `GL_SRGB8_ALPHA8` `GL_RENDERBUFFER` FBO + `glBlitFramebuffer` path gated on `has_srgb_ctrl` when Wayland `GL_BACK` reports `GL_LINEAR` despite `EGL_GL_COLORSPACE_SRGB_KHR`, e.g. NVIDIA `620.x`, plus lazy `RGBA16F` shader-blit fallback and 2 s foreground idle scratch trim `ui_gpu_trim_scratch` / `blood_linux_trim_gpu_scratch`), dropped unused `EGL_BUFFER_PRESERVED`, headless candidate-display fallback (`EGL_PLATFORM_DEVICE_EXT` / `EGL_PLATFORM_SURFACELESS_MESA`, NVIDIA + Mesa llvmpipe), dynamically growing staging buffers, and `ui_gpu_suspend_to_shm` / `ui_gpu_resume` (invoked after 3 s unfocused via `blood_linux_suspend_active_gpu()` -> `6 MiB` BG VRAM).
- **`pkg/ui/linux/ui_linux.h`**: added `UI_LINUX_HAS_GLES` (defaults `1` on Linux, aliases `UI_LINUX_HAS_WGPU=1` unless overridden to `0`); shrank `UI_ATLAS_DIM` `2048u → 1024u`.
- **`pkg/ui/linux/text_linux.c`**: exposed `blood_linux_text_get_sys_face` / `blood_linux_text_get_base_fallback` so `gles_text_measure.c` reuses Fontconfig paths without duplicate `FcInit()` + `FcFontMatch`.
- **`pkg/ui/linux/wayland_linux.c`**: (1) minimal surgical patch under `#ifdef UI_LINUX_SHELL_UNITY` wiring `wl_data_offer` / `enter` / `leave` / `drop` for `text/uri-list` into a bounded 128 KiB mutex-guarded queue exposed via `blood_linux_drain_file_drops(uint8_t *out, uint64_t cap)` (bridged via weak symbol in `blood/shiv_platform/platform_shim.c`), and (2) `wl_shm` CPU-boot first frame + `ui_gpu_create_lazy` + blur `ui_gpu_suspend_to_shm` on `XDG_TOPLEVEL_STATE_ACTIVATED` loss.
- **`pkg/ui/linux/shell_linux.c`**: `ui_linux_poll_fds` checks `timeout != 0` so `poll(-1)` arms FD watches, and `clamp_wait_ms` allows `UINT64_MAX` (`-1` infinite) or up to `60_000 ms` when no ticks/key-repeats are active.
- **2026-12-28 Vein Linux EGL/GLES3/Wayland/Fontconfig sync (`pkg/ui/linux/{wayland_linux.c,shell_linux.h,ui_linux.h,gles_linux.c,shell_linux.c,gles_prog_cache.h,text_linux.c,gles_text_measure.c}`):** ported `wayland_commit_shm_boot` on `defer_show`/`wayland_set_visible`, race-free two-step pre-swap blur snapshot (`ui_gpu_arm_suspend_snapshot` + `ui_gpu_take_shm_snapshot` + `wayland_attach_shm_snapshot`), lazy `ensure_text(g)` + lazy Fontconfig, `LIBGL_ALWAYS_SOFTWARE=1` surfaceless-first ordering (eliminating `MESA-EGL` warning), `GL_NUM_PROGRAM_BINARY_FORMATS` guard + `fsync` crash safety in `gles_prog_cache.h`, and 16-slot fallback + `HB_BUFFER_CLUSTER_LEVEL_MONOTONE_CHARACTERS` parity in `gles_text_measure.c` (preserving Shiv's Wayland DnD hook, `gles_thumb_atlas.h`, and `shiv` cache/memfd names).

## Remaining Linux `pkg/ui` Items

1. **Wayland horizontal scroll** (`pkg/ui/linux/wayland_linux.c:730`) — filters out non-vertical axes (`if (axis != WL_POINTER_AXIS_VERTICAL_SCROLL) return;`).
2. **X11 cursor shapes** — `x11_set_cursor` exists in `pkg/ui/linux/x11_linux.c:1740` (using core X11 cursor font glyphs `xcb_cursor_t` in `shell_linux.h`), while Wayland uses `wp_cursor_shape_device_v1`. Verify all cursor shapes (`resize`, `pointer`, `text`, `grab`) visually under X11/XWayland.
3. **AT-SPI2 accessibility (`UI_CAP_A11Y`)** — still gated off (`UI_LINUX_A11Y_ENABLED == 0` in `pkg/ui/linux/shell_linux.c` and `shell_linux.h`).
4. **`pkg/ui/desktop` stubbed on Linux** — `pkg/ui/desktop/package.blood` still links `desktop_stub.c` on Linux (`open_files`, `save_file`, `open_url`, notifications return unsupported). Shiv works around this cleanly via `blood/shiv_platform` (`posix_spawnp` + `xdg-open` + `zenity`/`kdialog` + `wl-copy`/`wl-paste`/`xclip`).
5. **Sortable reorder list** — no built-in `sortable` widget in `ui.kit`; implemented in `shiv_ui` using pointer input and `pkg/motion` springs.
6. **External-dep `Cap.Unsafe` policy** — `pkg/*` stays vendored locally inside the workspace until Blood allows `Cap.Unsafe` on external `.blood/pkgs/*` dependencies.

## Optional Mod Foundry Features (Explicitly Out of Scope)

Matching shipped Rust `shiv` (`default-features = false`), these optional features are **not** ported:
- `vpkmanager` `audio-edit` (`symphonia`)
- `vpkmanager` `texture-edit` (`bcdec_rs`, `intel_tex_2`, `rayon`, `image`)
- `source2-model` `full` (`meshopt`, `texture2ddecoder`)

## Upstream Sync Checklist

When bumping Blood beyond `v0.0.29` / `grisetio/blood-nix` (`5c5108d`):

1. Re-apply the `pkg/ui/linux/wayland_linux.c` `blood_linux_drain_file_drops` patch (or drop it if upstream promotes `CAP_FILE_DROP` in `pkg/ui/window/caps.blood` and implements `wl_data_device` URI drop).
2. Re-check `pkg/tls` for TLS 1.2 fallback, session resumption, and security audit status.
3. Re-check `pkg/http` for built-in streaming `max_response_bytes` enforcement and `br` (Brotli) decompression.
4. Re-check `pkg/ui/linux/wayland_linux.c` for horizontal scroll (`WL_POINTER_AXIS_HORIZONTAL_SCROLL`).
5. Re-check `pkg/ui/linux/shell_linux.c` for `UI_LINUX_A11Y_ENABLED` / AT-SPI2 readiness.
6. Re-check `pkg/ui/desktop/package.blood` for a real Linux backend replacing `desktop_stub.c`.
7. Run `nix develop -c blood check`, `blood lint`, `blood test`, `blood build shiv_ui.main -o target/shiv`, and verify headless `--scene ... --headless-render ...` screenshots before committing the bump.
