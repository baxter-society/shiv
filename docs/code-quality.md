# How Shiv stays correct

This document is Shiv's project-specific bug-to-enforcer registry on top of
`docs/engineering-core.md` (`Exemplar` profile), adapted to the **Blood `v0.0.29`**
workspace (`blood/*` + vendored `pkg/*`). Run all checks inside `devenv shell`
or `nix develop` (Blood `v0.0.29`, EGL 1.5 / GLES 3.0 renderer).

Every rule names the mechanism that enforces it (type system, capability check,
compiler lint, static guard, or test) so a future change that weakens the
mechanism is visible in review.

## Current Enforcer Matrix

| Rule | Enforcer |
|---|---|
| Type safety, ownership, zero warnings, zero `allow` suppressions | `blood check` + `blood lint` + `blood-lint.json` (`"allow": []`; affine handles registered) |
| Explicit capability & FFI confinement | Blood `caps` / `test_caps` in each `package.blood`; `allow_ffi: true` required on every dependent of `shiv_platform` (`source2`, `vpk_parser`, `kv_parser`, `shiv_api` are pure Blood, zero FFI) |
| Pak numbers come from one occupied set (`addons` + `addons2..10` + sidecars) | Private file-only helper in `shiv_core/pak_slot.blood` + `shiv_core` occupancy tests + `shiv_tool guards --strict` |
| One lock for everything touching pak numbers (`InstallPermit`) | `InstallGuard` mints private/linear `InstallPermit` required by pak rename and slot-allocation functions in `shiv_core` |
| Bounded archive extraction (`.zip`/`.7z`/`.rar`/`.rar5`/`.tar`) & raw-DEFLATE | `shiv_platform/archive.blood` + `platform_shim.c` (`libarchive` + `zlib`): rejects `..`, absolute/drive paths, control chars, symlinks/hardlinks/FIFOs/devices/sockets, enforces `max_entries` & `max_total_bytes` on metadata and streamed reads; `ensure_dir_no_symlink_under` + `O_NOFOLLOW`; hermetic tests in `platform_tests.blood` |
| Bounded HTTP/TLS, no userinfo, no HTTPS→HTTP downgrade, redirect hop cap `<= 5` | `shiv_api/http.blood`: `MAX_REDIRECTS = 5`, `validate_safe_url`, `validate_redirect_hop`, `origin_allowed`, `append_bounded` (compensating for `pkg/http`'s streaming `open` not enforcing `max_response_bytes`); 15 hermetic tests in `shiv_api` |
| Cryptographic update & CompLock feed verification | `shiv_api/signature.blood` (`Minisign` via `std.crypto.ed25519` + `std.crypto.blake2b`, raw Ed25519, SHA-256 via `std.crypto.sha256`) + `shiv_api/github.blood` pinned origins (`UPDATES_REPO`, `UPDATE_PUBLIC_KEY`, `COMPLOCK_MIRROR_ORIGIN`) |
| Safe desktop integration (no shell injection, scheme allowlist) | `shiv_platform/desktop.blood` + `platform_shim.c`: `validate_url` (`http://`, `https://`, `steam://` only), `posix_spawnp` arg arrays only, bounded `AF_UNIX` IPC & Discord framing (`MAX_DEEP_LINK_BYTES`, `MAX_DISCORD_FRAME_BYTES`) |
| Compact SoA catalog & zero-alloc hot paths | `shiv_api/query.blood` (`ModRow` 36 B `<= 40 B` budget, contiguous UTF-8 & ASCII-folded search slabs, reusable `Vec<u32>` buffer; 14k-mod search `0.021–0.032 ms` in `--release`) + `@budget(max_heap_allocs: 0)` tests |
| KeyValues token limits & faithful roundtrip | `kv_parser/tokenizer.blood` (1024 B default UTF-8 limit), serializer preserving comments/order; 27 hermetic tests in `kv_parser` |
| VPK v1/v2 integrity & Source 2 KV3 bounds | `vpk_parser` (CRC32/XXH64/SHA-256, 8 tests) + `source2` (`std.compress.zstd` prefix scan + `pkg/lz4`, `resource_id`, `pack_directory`, `VpkArchive`, 8 tests) |
| Never block the UI event loop | Keep filesystem, process, HTTP/TLS, archive, `CatalogIndex.build`, C FFI, and `sleep` off `shiv_ui` view/widget/theme modules; enforced by `shiv_tool guards --strict` |
| C-shim safety (`O_CLOEXEC`, `EINTR`, `lstat`/`O_NOFOLLOW`, parent `fsync`, `sd_bus_error_free`) | Code review + `just c-check` (`clang -std=c11 -Wall -Wextra -Werror -fsyntax-only` on `platform_shim.c` & `platform_ipc_fs.c`) |
| File size (`<= 1500` lines `.blood`/`.c`) & folder shape (`<= 40` `.blood` files/dir) | `shiv_tool guards --strict` (all `.blood`/`.c` files `<= 1500` lines; `platform_shim.c` split under limit) |
| Private paths / hostnames / CGNAT IPs forbidden | `shiv_tool guards --strict` |
| Zero dead code, duplication, or functions > 25 complexity | `bandage --fail-on warn blood --top 0` & `bandage complexity --fail-on warn blood --top 0` (`v0.2.1`) + Guard 13 (no `bandage-ignore` or weakened `bandage.toml`) |
| No host desktop side-effects from tests | Guard 11 (`WorkerContext { isolated: true }`, `SimSysEnv`), Guard 12 (`ctx.isolated` before host launchers/openers/pickers/clipboard), and runtime kill-switch `SHIV_TEST_BLOCK_HOST_OPEN=1` in `platform_shim.c` |
| CompLock origin & revision invariants + flake test sync | Guard 14 (no `deadlockconfig.com` endpoints in CompLock UI, `complock_revision` required on unpack) + Guard 15 (every `*test*.blood` listed in `flake.nix` `testFiles`) |
| Renderer strings, brand icon parity & worker wake pairing | Guard 16 (no stale `Rune wgpu`/`wgpu-native` strings in `shiv_ui`/`i18n`), Guard 17 (Throwing Knife SVG parity + packaging icons), Guard 18 (`mark_worker_ready(` paired near every `ev_tx.try_send(`) |
| Multi-step real user journeys & black-box binary E2E smoke | `blood/shiv_ui/tests/app_journey_tests.blood` (5 journeys + layout lint) & `scripts/app_e2e_smoke.py` (`just e2e-smoke`: ELF hygiene, 14-scene SW-EGL smoke, CLI/security lifecycle, real `AF_UNIX` IPC) |
| Live upstream API & mirror contracts | `blood/shiv_api/live_contract.blood` via `just api-contract` and daily `.github/workflows/api-contract.yml` |
| Differential CLI & on-disk parity vs Rust `v0.34.0` | `scripts/differential_parity.py` (`just diff-parity` and `.github/workflows/blood-ci.yml`) |
| Single Blood `v0.0.29` / `blood-nix` (`5c5108d`) pin | `workspace.blood` (`toolchain: "0.0.29"`), `flake.nix`, `flake.lock`, `.github/workflows/blood-ci.yml` |
| Headless UI & showcase screenshot integrity | `ui.Scene` tests + `scripts/check_screenshots.py` (`just check-screenshots`, `1440x810`, luma/variance/diff bounds vs `docs/assets/shiv-*.webp`) |
| Honest `default-features = false` dependency surface | Optional Mod Foundry codecs (`symphonia`, `bcdec_rs`, `intel_tex_2`, `meshopt`, `texture2ddecoder`) excluded by design from `source2` and `shiv_repair` |

## Honest Error Variants

Error types must name the real cause rather than collapsing distinct failures:

- `shiv_api.ApiError`: keeps `Http`, `Network`, `RedirectRefused`, `Parse`, `Io`, `Signature`, `EmptyDownload`, `Incomplete`, and `Cancelled` distinct. A socket failure is reported as `Network`, never `Io` ("file error").
- `shiv_core` `SidecarError::PakPush` (ported from Rust): distinguishes a VPK being pushed past slot 99 from an out-of-range user input.
- `shiv_platform.Error`: wraps explicit `SHIV_*` status codes via `check_code`, distinguishing path/symlink refusals, archive byte/entry-limit refusals, URL scheme refusals, and IPC errors.
- `kv_parser.KvError`, `vpk_parser.VpkError`, and `source2.{DecodeError, EncodeError, VpkManagerError, Source2Error, RepairError}` report exact parser/format failure causes.

## Core Domain Invariants (Carried from Rust `shiv`)

### 1. Validate before you compute, refuse before you touch
Range and capacity checks run *before* overflow-prone arithmetic (`pak > 99` before `pak + take - 1`) and before the first file is deleted or renamed. A refused call leaves disk and state byte-identical.

### 2. One lock for everything that touches pak numbers
Every function that allocates a pak number or renames a `pakNN` file requires `InstallPermit`, minted only by `InstallGuard`. The lock is non-reentrant; cancellation checks happen after acquire.

### 3. Pak numbers come from one occupied set
`pak_slot.occupied` is the union of pak numbers from files in `addons` (and overflow shards `addons2..10`) and sidecars. `pak_slot.free_slots` is how a new mod claims a slot. While CompLock is installed, slots `1..=complock.last_slot()` stay reserved for the pack unless nothing above is left.

### 4. Never default a bool while skipping `false` in serialization
For Interchange bundles where a reader defaults `selected` to `true`, always emit `selected` explicitly so `false` survives round-tripping.

### 5. CompLock data never bumps the app
Shiv fetches live CompLock pack data and Enhanced HUD++ from the `baxter-society/complock` GitHub Pages mirror (`COMPLOCK_MIRROR_ORIGIN`, capped sizes) with GitHub Releases fallback, Ed25519/SHA-256 verification, and model-level gating (`model <= MODEL_LEVEL`, `app_min <= PACK_APP_VERSION`). Unmapped rendering overrides inside `SceneSystem`, `WorldRenderer`, `Particles`, `RenderSystem`, or `Engine2` fail closed with `UnmappedGameinfoChange`.

### 6. Read-only `gameinfo.gi` is the attribute, not a failed open
Refuse edits cleanly when the file is read-only without clobbering attributes; resolve symlinks before atomic sibling replace, preserve mode, and refresh `gameinfo.gi.shiv-orig` when resetting.

### 7. Locale catalogs stay aligned & zero hardcoded UI strings
All 8 locale catalogs (`en`, `de`, `nl`, `fr`, `es`, `ru`, `zh-hans`, `ja`) stay aligned on singular keys, CLDR plural forms, placeholders, and non-empty values. Visible UI strings route through `shiv_ui`'s i18n table rather than hardcoded literals.

### 8. Explicit UI state machines & compact layouts
Stateful UI workflows use mutually exclusive `enum` state machines (`ThemePickerState`, `EyeBlink`, catalog/repair/install phases) rather than parallel boolean flags or unbounded `< 10 s` wake timers. Hot row types stay compact (`ModRow` is 36 B in `shiv_api/query.blood`).

### 9. Hermetic tests assert invariants
Tests own the files they create via `std.r#test.TempDir` (never fixed shared paths or live user config directories). Prefer invariant/property checks over hand-computed examples. Note: for `AF_UNIX` tests on Linux, use `TempDir.new_in("/tmp", "si_")` so socket paths stay below the 108-byte `sun_path` limit.

### 10. A second pair of eyes for every feature
Every feature PR gets two review passes (core logic / trust boundaries, and UI/worker races), converting each finding into a fix, a regression/invariant test, or an enforcer so the same class of mistake cannot ship twice.
