# AGENTS.md — `shiv`

**Shiv — Native Deadlock Mod Manager written in Blood.**

This file is the entry point for any LLM (or human) picking up work here.
Shiv is migrating to pure **Blood `v0.0.29`** (`.blood`) with the vendored
`pkg/ui` GPU toolkit (Linux EGL 1.5 / GLES 3.0 renderer).

Profile: **`docs/engineering-core.md` (`Exemplar`)**.

> [!WARNING]
> **Toolchain trap:** the host `PATH` may contain an older `blood` (e.g.
> `0.0.22`). Run **every** `blood`, `just`, and build command inside
> `nix develop`, which provides Blood **`v0.0.29`** (`store vintage #0a10e4f8`,
> compiler `#60aab0c7`, upstream tag `e81cbcb1b714fe58b5f7105029795fb684385674`)
> and Shiv's Linux EGL 1.5 / GLES 3.0 renderer via `grisetio/blood-nix`
> (`5c5108debc7a5a2be5c2e363344d3071f0c2d843`).

## Read these first, in order

1. **`docs/engineering-core.md`** — reusable rule core (`Exemplar` profile, ownership, zero-alloc discipline, C-shim hardening, explicit state machines).
2. **`docs/code-quality.md`** — Shiv's bug-to-enforcer registry and trust boundaries.
3. **`docs/blood-ui-gaps.md`** — live Blood `v0.0.29` migration ledger, Wave 1–4 status, `v0.0.29` sync notes, `pkg/tls` findings, and remaining Linux `pkg/ui` gaps.
4. **`docs/proof-plan.md`** — performance gates, proof obligations, and review protocol.
5. **`docs/design.md`** — UI design system (palette tokens, typography, Settings kit, anchored popovers, motion, radii).
6. **`docs/blood-best-practices.md`** — Blood `v0.0.29` systems, zero-alloc, layout, `pkg/ui`, and C-shim patterns.
7. **On demand (before perf work or releases):** **`docs/perf-results.md`** (historical Rust/DMM/Grimoire baseline; Wave 4 `perf-bench` will add Blood numbers) and **`docs/perf-history.md`**.

## Workspace map

Active Blood `v0.0.29` workspace (`workspace.blood`):

| Package | Tier | Responsibility |
|---|---|---|
| `shiv_ui` (`blood/shiv_ui`) | First-Party (`strict`, entry `shiv_ui.main`) | Native GPU desktop frontend (`pkg/ui` + `ui.app` + `ui.tokens`): Brass Noir themes, i18n, virtualized screens, headless `ui.Scene` / `--headless-render` screenshots. |
| `shiv_app` (`blood/shiv_app`) | First-Party (`strict`) | UI-agnostic app logic: CLI, logging, formatting, descriptions, link classification, source filter, `PackStore`, worker runtime, game locator, thumbnails, CompLock calc, update target detection. |
| `shiv_core` (`blood/shiv_core`) | First-Party (`strict`) | Game discovery, VPK install (`InstallGuard`/`InstallPermit`), pak slots (`pak_slot`), sidecars, Vault-backed profiles, `mp1:` share codes, Interchange v1, CompLock, settings, Steam accounts. |
| `shiv_repair` (`blood/shiv_repair`) | First-Party wrapper + upstream-synced port | Post-patch mod health checks, `vdata_history`, `localization_overlay`, `repair_backup`, `api.rs` (`analyze`/`apply`/`restore_last`). Upstream commit tracked in `docs/upstream.json`. |
| `shiv_api` (`blood/shiv_api`) | First-Party (`strict`, pure Blood) | Deadlock Mods catalog + SoA `CatalogIndex` (14k-mod search `0.021–0.032 ms`), GameBanana, native `dmm-source` registries, GitHub Releases, Minisign/Ed25519 verification, bounded `pkg/http` (`http.Client.Reactor` + `http.HostCache` / `HostLookup.Cached`) + explicit `tls.Tls` (`tls.Unaudited`) client. |
| `shiv_platform` (`blood/shiv_platform`) | First-Party (`strict`, C FFI shim) | Bounded `libarchive` extraction (`.zip`/`.7z`/`.rar`/`.rar5`/`.tar`), `zlib` raw-DEFLATE, `xdg-open`/portal pickers, `AF_UNIX` single-instance & Discord IPC, `FICLONE` `reflink_or_copy`, atomic writes, `malloc_trim_zero`, `/proc/self/smaps_rollup` memory stats, Wayland DnD bridge, Omarchy theme reader. |
| `source2` (`blood/source2`) | First-Party (`strict`, pure Blood) | Shipped subset (`default-features = false`) of `vpkmanager` + `source2-model`: Source 2 `Resource`, binary KV3 v1–v5 (`std.compress.zstd` + `pkg/lz4`), `pack_directory` (`std.hash.crc32`), `material_repair`, `resource_id`, `VpkArchive`. |
| `vpk_parser` (`blood/vpk_parser`) | First-Party (`strict`, pure Blood) | VPK v1/v2 header & directory tree parser, CRC32/XXH64/SHA-256 verification, entry lookup and extraction. |
| `kv_parser` (`blood/kv_parser`) | First-Party (`strict`, pure Blood) | KeyValues (VDF) tokenizer (1024 B default limit), AST, parser, serializer preserving formatting/comments, Valve condition evaluator, diff engine, `gameinfo.gi` helpers. |
| `shiv_tool` *(planned Wave 4)* | First-Party (`strict`) | Repository guardrails CLI (`guards`: boundaries, rev pin, empty lint allowlist, UI event-loop guard, file/folder caps, private-string scan, dep budget). |
| `pkg/*` | Vendored | `ui`, `ui.app`, `ui.authority`, `ui.doc`, `ui.handoff`, `ui.render_plan`, `ui.tokens`, `abi`, `verify`, `http`, `http.tls`, `tls`, `tls.io`, `lz4`, `zip`, `xz`, `image`, `color`, `gpu`, `motion`, `fuzzy`, `semver`, `time`, `log`, `html`, `schedule`. Synced from Blood `v0.0.29` (`blood-nix` `5c5108d`; `pkg/ui/inbox` and `pkg/log/otlp` removed upstream in `v0.0.26`) plus local `pkg/ui/linux/*.c` patches. |

> [!NOTE]
> Legacy Rust crates (`crates/`) remain in the tree as **read-only port
> references** until Phase 5 completes. Do not add new features in Rust/Cargo.

### Dependency direction

- `shiv_ui` → `shiv_app`, `shiv_core`, `shiv_repair`, `shiv_api`, `shiv_platform`, `ui`, `ui.app`, `ui.tokens`, `color`, `motion`, `fuzzy`, `image`
- `shiv_app` → `shiv_core`, `shiv_repair`, `shiv_api`, `shiv_platform`, `http`, `http.tls`, `image`, `log`, `semver`, `time`
- `shiv_repair` → `shiv_core`, `source2`, `vpk_parser`, `kv_parser`, `xz`
- `shiv_core` → `shiv_platform`, `shiv_api`, `source2`, `vpk_parser`, `kv_parser`, `zip`, `xz`, `semver`, `time`
- `shiv_api` → `http`, `http.tls`, `tls`, `tls.io`, `image`, `semver`, `time`
- `shiv_platform` → `zip` (declares `ffi:` for `platform_shim.c`; dependents must declare `allow_ffi: true` on `Dep { name: "shiv_platform" }`)
- `source2` → `lz4`, `kv_parser`, `vpk_parser` (pure Blood, zero FFI)
- `vpk_parser`, `kv_parser` → pure Blood stdlib only (`kv_parser` has `caps: []`)
- Library packages never depend on `shiv_ui`, `ui`, or `shiv_tool`.

## Where the work is

Check live open issues (always pass `--repo baxter-society/shiv`):

```sh
gh issue list --repo baxter-society/shiv --state open
```

Pick one issue or one coherent concern per PR, with its own proof.

## Common Mistakes & Anti-Bug Rules

- **Zero lint suppressions.** Keep `blood-lint.json` at `"allow": []` (fix findings at the root instead of adding allowlist entries or widening visibility). Register affine handle types in `"affine"` as needed (`shiv_platform.UnixListener`, `shiv_platform.UnixStream` are `linear struct`s).
- **Zero-copy & value types on hot paths.** Prefer byte/string views, contiguous SoA slabs (`CatalogIndex`'s 36 B `ModRow`), `Bytes`, and `@derive(Copy)` for small PODs over cloning strings or `Vec`s in loops. Guard tight pure helpers with `@budget(max_heap_allocs: 0)` tests where practical.
- **Never block the UI event loop.** Keep filesystem, process, HTTP/TLS, archive extraction, `CatalogIndex.build`, C FFI I/O, and `sleep` calls out of UI view/widget/theme modules; route side effects through worker tasks and explicit `Effect`s.
- **C-shim hardening.** Every C shim (`blood/shiv_platform/platform_shim.c`, vendored `pkg/ui/linux/*.c`) must use `O_CLOEXEC`, retry `EINTR`, verify non-symlink regular files (`lstat` / `S_ISDIR` / `O_NOFOLLOW`), `fsync` parent directories on atomic writes, free D-Bus errors (`sd_bus_error_free`), avoid returning stack pointers across timeouts, and reject shell injection (`posix_spawnp` arg arrays only).
- **UTF-8 safety.** Never slice strings at raw byte offsets for truncation, redaction, or search snippets; split on valid UTF-8 codepoint boundaries.
- **File size & shape.** Keep every `.blood` and `.c` file `<= 1500` lines and every package directory `<= 40` `.blood` files.
- **No Rust, no Cargo (target post-Phase 5).** New code is pure Blood (`.blood`) plus minimal C shims in `shiv_platform` and documented `pkg/ui` backports. `crates/` stays read-only until removed after Phase 5 parity.
- **Explicit state machines & rest-safe UI.** Model multi-phase flows with explicit `enum` variants rather than parallel `bool`/`Option` flags; screen routing uses the typed `Screen` enum, never raw integers. Avoid unbounded recurring wake timers while focused and idle.
- **Keep `gh` scoped.** Always pass `--repo baxter-society/shiv` to `gh` commands.
- **Keep `pkg/ui` edits minimal.** Only edit `pkg/` when backporting an upstream fix or maintaining Shiv's documented `pkg/ui/linux/wayland_linux.c` DnD hook; record changes in `docs/blood-ui-gaps.md`.

## Key rules and what enforces them

| Rule | Enforcer |
|---|---|
| Type safety, ownership, zero warnings, zero `allow` suppressions | `blood check` + `blood lint` + `blood-lint.json` (`"allow": []`) |
| New pak numbers come from `pak_slot.occupied` / `pak_slot.free_slots`, never from files alone | Private file-only helper in `shiv_core/pak_slot.blood` + `shiv_tool guards` *(Wave 4)* |
| Every pak rename or slot allocation takes `InstallPermit`, minted only by `InstallGuard` | Type system (`linear`/private-field `InstallPermit`) + `shiv_core` tests |
| Bounded archives & HTTP/TLS (reject `..`, symlinks, userinfo, HTTPS→HTTP downgrade, oversize bodies, hop cap `<= 5`) | `shiv_platform/archive.blood` + `platform_shim.c`, `shiv_api/http.blood`, hermetic tests |
| Signed updates & CompLock feeds (Minisign + raw Ed25519 + SHA-256) | `shiv_api/signature.blood` + `shiv_api/github.blood` + vector tests |
| No blocking I/O, FFI/net calls, or `sleep` on the UI event loop | `shiv_tool guards` *(Wave 4)*; review rule meanwhile |
| Strict package boundaries, single Blood `v0.0.29` pin, no private paths/hosts/CGNAT IPs, file/folder caps (`<= 1500` / `<= 40`) | `workspace.blood`, `flake.nix`, `shiv_tool guards` *(Wave 4)* |
| Zero-alloc hot paths & parser/invariant proofs | `blood test` (`@budget(max_heap_allocs: 0)`, `pkg/verify`, hermetic `std.r#test.TempDir` tests) |
| Visual/UI parity & showcase screenshots | Headless `ui.Scene` + `target/shiv --scene <name> --headless-render <png>` + `docs/screenshots.md` |

Full provenance and trust-boundary details are in `docs/code-quality.md`.

## Verification

Run inside `nix develop` (Blood `v0.0.29` + Linux EGL 1.5 / GLES 3.0 renderer via `grisetio/blood-nix` `5c5108d`):

```sh
nix develop -c blood check
nix develop -c blood lint kv_parser vpk_parser source2 shiv_platform shiv_api shiv_core shiv_repair shiv_app shiv_ui
nix develop -c blood test kv_parser vpk_parser source2 shiv_platform shiv_api shiv_core shiv_repair shiv_app
nix develop -c blood build shiv_ui.main -o target/shiv
nix develop -c ./target/shiv --scene settings-brass --headless-render /tmp/settings-brass.png
nix build
```

When running parallel agents against the same worktree, isolate the build store with `BLOOD_DB=/tmp/blood-db-<name>` so packages do not contend on the default store lock.

For the remaining `pkg/ui` gaps and Wave 1/2/3/4 status, see `docs/blood-ui-gaps.md`.

## The non-negotiables

- No "what" inline comments; inline comments only for non-obvious **why** (1–2 lines). Doc comments (`///`) state contracts on public items.
- Keep `blood-lint.json` at `"allow": []` and keep tests hermetic (`std.r#test.TempDir`, never fixed shared paths or live user config directories).
- Never fabricate benchmark numbers or document unimplemented features or flags in `README.md` or `docs/`.
- Keep PR and verification summaries concise and signal-only: state what changed and what checks ran in 1–2 lines. Include speed, memory, or binary-size measurements **only** when the change touches hot paths, dependencies, memory, or build profiles.
