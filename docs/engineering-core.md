# Engineering Core (`Exemplar` Profile)

This document is Shiv's project-agnostic rule core on **Blood `v0.0.26`** (run
inside `nix develop`, which pins Blood `v0.0.26` via `grisetio/blood-nix`
`39f16cf`; active Linux renderer is EGL 1.5 / GLES 3.0). Project-specific invariants,
gates, and bug-to-enforcer tables live in `AGENTS.md` and `docs/code-quality.md`.

## Profiles

| Area | `Lean` (scripts, MVPs) | `Strict` (production apps & libs) | `Exemplar` (Shiv's target) |
| --- | --- | --- | --- |
| Purpose & visibility | No dead code, minimal visibility | Compiler-enforced dead-code/visibility hygiene | Strict + zero unused `pub` exports or speculative abstractions |
| Comments | No "what" comments; sparse "why" comments | `Lean` + doc contracts on public items | `Strict` + existing comments audited and retired |
| Errors & panics | Never swallow errors | Explicit `Result`/`Option`/`?`/`try`/`fails`; honest error variants | `Strict` + capability/linear tokens (`InstallPermit`) and rollback atomicity |
| Trust boundaries | Validate untrusted inputs | Path/URL/redirect/archive/size caps enforced | `Strict` + explicit regression tests per boundary |
| Tests | Happy path + bug regressions | Invariant/property tests for core logic | `Strict` + structural guards, fail-closed CI gates, headless `ui.Scene` |
| Proofs & perf gates | Only when bottlenecked | Measurements for perf/architecture decisions | Recorded baselines, `@budget(max_heap_allocs: 0)` hot paths, memory/alloc ceilings |
| Standing PR question | What did you prove? | What did you prove? Any regressions? | What did you prove? (mandatory) Faster? Smaller? |

## The Six Laws

### 1. Every symbol earns its place
- Default to private (`priv` / unexported); widen to `pub` only when another module or package genuinely consumes the symbol.
- Never widen visibility to silence lint warnings and avoid speculative abstractions or single-implementation interfaces without a test seam.
- Keep `blood-lint.json` clean (`"allow": []`). Fix lint findings at the root rather than adding allowlist entries.

### 2. No "what" comments; "why" only where code and types cannot carry it
- Forbidden: inline comments that narrate what code does, section banners, commented-out code, and untracked `TODO`s.
- Allowed (sparingly, 1–2 lines): inline comments only for non-obvious **why** (OS/allocator/protocol quirks, C-shim safety invariants, ordering hazards).
- Doc comments (`///`) state contracts on public items (purpose, invariants, refusal reasons) and on private items only when an automated guard reads them.

### 3. Names and control flow match intent
- Queries and constructors name what they return (`free_slots`, `pak_of`); side-effecting operations carry a verb (`install_files`, `apply`, `restore_last`).
- Early returns for every refusal; avoid nesting deeper than three levels; avoid magic numbers (use enums/types for `Screen` routes, error codes, and UI phases).
- Model stateful flows with explicit `enum` state machines whose variants carry only valid state data rather than parallel `bool`/`Option` flags.
- File size cap: `<= 1500` lines per `.blood` or `.c` file and `<= 40` `.blood` files per package directory.

### 4. Validate before computing, refuse before touching, guard every trust boundary
- Range, capacity, UTF-8 boundary, and permission checks run before overflow-prone arithmetic and before the first disk or state mutation; refused calls leave disk and state unchanged.
- Error variants name the actual cause (never report a network socket error as a file error, or a push-past-99 error as an out-of-range input).
- Every trust boundary is guarded before work begins:
  - **External paths & archives:** reject traversal (`..`), absolute/drive paths, control characters, symlinks, hardlinks, FIFOs, devices, and sockets before reading, extracting, or deleting. Enforce `max_entries` and `max_total_bytes` on both metadata and streamed reads.
  - **External URLs & redirects:** validate scheme and allowed origins on **every hop** (`<= 5` hops); reject userinfo (`user:pass@`), malformed authorities, and HTTPS→HTTP downgrades.
  - **Untrusted streams/decoders:** enforce explicit byte ceilings before buffering or decoding (note `pkg/http`'s streaming `open` requires caller-enforced read caps — handled by `shiv_api/http.blood`).
  - **Local atomic writes:** write to a temp sibling, `chmod` (`0o644` for shared files, `0o600` for secrets), `fsync`, rename, and `fsync` the parent directory.
  - **Signatures & updates:** verify Minisign (`std.crypto.ed25519` + `std.crypto.blake2b`), raw Ed25519 (CompLock feeds), and SHA-256 (`std.crypto.sha256`) before applying external updates or pack data.
- **No cross-thread UI state coupling:** snapshot inputs before spawning workers and route completions back to the UI thread cleanly. Never block the UI event loop with filesystem, process, HTTP/TLS, archive, or `sleep` calls.
- **Bounded caches:** process-lifetime caches stay within explicit budgets or release back to the OS when idle.

### 5. Rules live in the build, not in hope
- Every standing rule names its automated enforcer (type system > compiler lint > static guard > test > CI gate).
- Prefer compile-time visibility and capability tokens (`InstallPermit`, `linear struct`, Blood `caps` / `allow_ffi`) over text-scanning scripts whenever the language can express the rule.
- Static guards and CI gates must **fail closed** (missing baselines or parse errors fail the gate, never exit green) and document their known blind spots explicitly.
- Mark workspace package tiers explicitly (`First-Party` vs `Vendored`) so no package sits in an unguarded middle ground.
- Every bug representing a class of mistakes becomes a rule plus a regression/invariant test.

### 6. Decisions carry measurements (`Strict` / `Exemplar`)
- Performance, memory, dependency, and architecture decisions name the rejected alternatives and commit the measurement (date, machine, method, command) beside the code. Obvious choices say so in one line.
- Tests assert invariants across generated or boundary inputs (`pkg/verify`, property tests) rather than only hand-computed examples.
- Every PR answers: *What did you prove?* (mandatory) — and under `Exemplar`: *What did you make faster? What did you make smaller?* (honest "not a target of this PR; existing gates unchanged" is valid when proof is a correctness/security gate).

## Blood `v0.0.26` Performance & C-Shim Discipline

- **Zero-allocation hot paths.** Guard tight pure helpers with `@budget(max_heap_allocs: 0)` tests and prefer contiguous SoA slabs (`CatalogIndex`'s 36 B `ModRow`), byte/string views, `Bytes`, and `@derive(Copy)` value types over cloning in loops.
- **No floating-point drift on periodic FX.** Drive looping animations with integer modulo arithmetic rather than accumulating `f32` phase deltas.
- **C-shim hardening.** Native C shims (`blood/shiv_platform/platform_shim.c`, vendored `pkg/ui/linux/*.c`) must use `O_CLOEXEC`, retry `EINTR`, verify `lstat`/`S_ISDIR`/`O_NOFOLLOW`, `fsync` parent directories on atomic writes, free D-Bus errors (`sd_bus_error_free`), avoid stack pointers across timeouts, and spawn subprocesses exclusively via `posix_spawnp` arg arrays (zero shell injection).
- **Measure before optimizing further.** Use `blood test --release`, `shiv_platform.self_memory_stats()` (`/proc/self/smaps_rollup` + `/proc/self/status` `rss_kb`, `pss_kb`, `anon_kb`, `vm_hwm_kb`), and headless rendering timings. Never measure `VmRSS` alone as a proxy for private memory.
