## Summary

-

## What did you prove?

-

## Verification

Run inside `nix develop` (Blood `v0.0.23` + `blood-ui` `wgpu-native v29.0.1.1` via `grisetio/blood-nix` `40f6e6e`):

- [ ] `blood check` passes
- [ ] `blood lint` passes on all affected packages with `blood-lint.json` `"allow": []`
- [ ] `blood test` passes (hermetic `std.r#test.TempDir` suites, `@budget(max_heap_allocs: 0)` where applicable)
- [ ] `shiv_tool guards` passes *(once Wave 4 lands: boundaries, rev pin, empty lint allowlist, UI event-loop guard, private strings, file/folder caps)*
- [ ] `blood build shiv_ui.main -o target/shiv` builds (when `pkg/ui`, `shiv_platform`, or `shiv_ui` changed)
- [ ] Headless screenshot verification (`./target/shiv --scene <name> --headless-render <png>`) passes when visible UI changed
- [ ] `nix build` succeeds (when flake, packaging, or dependencies changed)

<!-- Include only if this PR touches hot paths, memory, dependencies, or build profiles:
## Perf / Size
-
-->
