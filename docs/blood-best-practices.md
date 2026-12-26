# Blood `v0.0.23` Systems, Memory & UI Best Practices

Engineering reference companion to [`AGENTS.md`](../AGENTS.md) and
[`docs/engineering-core.md`](engineering-core.md) (`Exemplar`). Adapted from
`docs/rust-best-practices.md` for Shiv's pure Blood `v0.0.23` workspace
(`blood/*` + vendored `pkg/*`).

## 1. Zero-copy, borrowing & allocation discipline

- **Zero-allocation hot paths (`@budget`).** Guard tight pure helpers with
  `@budget(max_heap_allocs: 0)` tests so unintended allocations fail CI
  immediately instead of slipping into keystroke, scroll, or parser loops.
- **Borrow / view instead of cloning.** Prefer byte/string slices, `view`
  borrows, `get_view`, and `Bytes` over cloning strings or `Vec`s in loops.
- **Use `@derive(Copy)` for small PODs.** Small metadata structs, IDs, enums,
  color tokens, and geometry values should be plain value types (`Copy`) rather
  than heap-allocated objects.
- **Reuse scratch buffers.** Avoid allocating per-keystroke result vectors;
  pass a reusable buffer (`CatalogIndex.query_into(..., mut out: Vec<u32>)`)
  and clear it between queries.
- **Prefer bounded arenas for batch work.** When parsing or building temporary
  ASTs/graphs for a single request or repair pass, allocate from an `Arena`
  that releases in one step instead of churning individual heap allocations.

## 2. Compact layouts & Structure-of-Arrays (SoA)

- **Design dense, fixed-stride rows.** `shiv_api/query.blood` models 14,000+
  mods with a **36-byte `ModRow`** (`<= 40 B` budget) storing offsets, lengths,
  flags, counts, and timestamps into contiguous UTF-8 display and pre-folded
  ASCII lowercase search slabs, plus a 128-bit char/bigram bloom mask and
  pre-sorted index permutations. On `--release`, repeated `"phantom blade"`
  searches average **`0.021–0.032 ms`** (6–10× faster than the `0.2 ms` target).
- **Avoid double indirection and dead capacity.** Pack immutable string and
  byte data into contiguous slabs rather than storing tens of thousands of tiny
  heap-allocated strings.
- **Use linear/affine types for resource ownership.** OS handles and locks that
  must be released or never duplicated use `linear struct` (e.g.
  `shiv_platform.UnixListener`, `shiv_platform.UnixStream`, and `InstallPermit`
  in `shiv_core`). Register non-linear handle structs in `blood-lint.json`'s
  `"affine"` list.
- **Box or outline cold error paths.** Keep hot error enums compact and name
  the real cause honestly (`ApiError.Network` vs `ApiError.Io`,
  `SidecarError::PakPush` vs `BadPak`).

## 3. Strings, UTF-8 & streaming parsing

- **UTF-8-safe slicing only.** Never truncate, redact, or search-slice strings
  at arbitrary byte indices; split only on valid UTF-8 codepoint boundaries.
- **ASCII fast paths with Unicode parity.** Pre-fold ASCII case once during
  indexing (`CatalogIndex`) and skip redundant Unicode case-folding copies
  when a string contains no non-ASCII characters.
- **Stream large JSON/archive payloads in one pass.** `shiv_api/dto.blood` uses
  a streaming zero-DOM catalog parser (`parse_catalog_bytes`) rather than
  materializing an intermediate DOM tree.
- **Enforce byte caps on every read loop.** Do not assume `pkg/http` enforces
  `max_response_bytes` on streaming responses — use `shiv_api/http.blood`'s
  `append_bounded` and explicit ceilings everywhere.

## 4. Capability discipline & explicit state machines

- **Keep capability sets minimal.** Declare only the `caps` each package
  genuinely uses (`kv_parser` has `caps: []`; `vpk_parser` and `source2` use
  only `caps: [.Fs]`, zero FFI). Remember that any dependent of an `ffi:`
  package (currently `shiv_platform`) must explicitly declare
  `allow_ffi: true` on that `Dep`.
- **Keep `blood-lint.json` at `"allow": []`.** Fix lint findings at the root
  instead of silencing them or widening visibility.
- **Explicit `enum` state machines.** Replace parallel `bool`/`Option` flags
  with mutually exclusive `enum` variants carrying only the data valid in that
  phase (`Screen`, `ThemePickerState`, `EyeBlink`, install/repair/catalog
  phases).

## 5. `pkg/ui` rendering, rest & memoization

- **Never block the UI event loop.** Keep filesystem, process, HTTP/TLS,
  archive extraction, `CatalogIndex.build`, C FFI I/O, and `sleep` calls out of
  view/widget/theme modules.
- **Memoize heavy lists with revision counters (`v.col_rev` / `v.list`).** Key
  virtualized list views and derived layout subtrees off explicit revision
  counters so unrelated state updates do not rebuild thousands of rows.
- **Keep resting windows wake-free.** Do not leave unbounded `< 10 s` periodic
  wake timers running while focused and idle; transition decorative animations
  (such as `EyeBlink`) cleanly to a zero-wake resting state.
- **Integer modulo for looping FX.** Drive periodic animations with integer
  modulo arithmetic rather than accumulating `f32` deltas to eliminate drift.
- **Minimize offscreen passes.** Restrict backdrop blur strictly to transient
  overlays (never persistent chrome), avoid zero-radius rounded clips, and
  avoid redundant nested rounded clips or container opacity passes.
- **Release backend memory when idle.** Call `shiv_platform.malloc_trim_zero()`
  off the UI thread at rest/trim points, and measure real private memory via
  `shiv_platform.self_memory_stats()` (`rss_kb`, `pss_kb`, `anon_kb`,
  `vm_hwm_kb` from `/proc/self/smaps_rollup` + `/proc/self/status`).

## 6. C-shim hardening (`blood/shiv_platform/platform_shim.c`)

- **File descriptors & signals:** Always set `O_CLOEXEC`, retry syscalls on
  `EINTR`, and keep handles inside mutex-guarded, generation-tagged tables.
- **Untrusted paths & archives:** Reject `..`, leading `/` or `\`, Windows
  drive prefixes, control characters, symlinks, hardlinks, FIFOs, devices, and
  sockets. Use `ensure_dir_no_symlink_under` + `O_NOFOLLOW` and enforce both
  `max_entries` and `max_total_bytes` on metadata and streamed bytes.
- **Atomic writes:** Write to a temp sibling, apply explicit permissions
  (`0o644` or `0o600`), `fsync` file, rename, and `fsync` parent directory.
- **Subprocesses & D-Bus:** Never invoke a shell (`system`/`popen`); use
  `posix_spawnp` with explicit arg arrays and validate URL schemes strictly
  (`http://`, `https://`, `steam://`). Free D-Bus errors with
  `sd_bus_error_free`.
- **Clean compilation:** Keep C shims warning-free under `-std=c11 -Wall
  -Wextra -Werror` and split files before exceeding 1,500 lines.

## 7. Build & test ergonomics

- **Always run inside `nix develop`** (avoids host `0.0.22` Blood trap).
- **Isolate parallel build stores** with `BLOOD_DB=/tmp/blood-db-<name>` when
  multiple agents check/test concurrently.
- **Hermetic tests only.** Always use `std.r#test.TempDir` (and
  `TempDir.new_in("/tmp", "si_")` for `AF_UNIX` tests on Linux to stay below the
  108-byte `sun_path` limit).
- **Verify UI changes headlessly.** Use `ui.Scene` unit checks and
  `target/shiv --scene <name> --headless-render <png>` before pushing.
