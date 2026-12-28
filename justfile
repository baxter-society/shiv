set shell := ["bash", "-euo", "pipefail", "-c"]
set positional-arguments := true

pkgs := "kv_parser vpk_parser source2 shiv_platform shiv_api shiv_core shiv_repair shiv_app shiv_ui shiv_tool"

# Run full Blood CI checks (run inside `devenv shell` or `nix develop`)
ci: check lint test guards bandage c-check

# Type-check all first-party Blood packages
check:
    blood check {{pkgs}}

# Lint all first-party Blood packages (blood-lint.json allowlist stays empty)
lint:
    blood lint {{pkgs}}

# Run all first-party Blood test suites
test *args:
    #!/usr/bin/env bash
    set -euo pipefail
    export SHIV_TEST_BLOCK_HOST_OPEN=1
    if [ "$(uname -s)" = "Linux" ]; then
        export BLOOD_HOST_CC="${BLOOD_HOST_CC:-clang}"
        export BLOOD_CC="${BLOOD_CC:-$PWD/blood/scripts/ui-cc.sh}"
    fi
    if [ "$#" -eq 0 ]; then
        mapfile -t test_files < <(find blood/kv_parser blood/vpk_parser blood/source2 blood/shiv_platform blood/shiv_api blood/shiv_core blood/shiv_repair blood/shiv_app blood/shiv_ui blood/shiv_tool -name "*test*.blood" | sort)
        blood test "${test_files[@]}"
    else
        blood test "$@"
    fi

# Build and run the Blood-native repository guardrails CLI
guards *args:
    mkdir -p target
    blood build shiv_tool.main -o target/shiv-tool
    ./target/shiv-tool guards . {{args}}

# Enforce zero dead code, duplication, and complexity (>25) via bandage
bandage:
    bandage --fail-on warn blood --top 0
    bandage complexity --fail-on warn blood --top 0

# Strict C11 warning-as-error syntax check on first-party platform shims
c-check:
    clang -std=c11 -Wall -Wextra -Werror -Wno-unused-command-line-argument -fsyntax-only -Iblood/shiv_platform blood/shiv_platform/platform_shim.c blood/shiv_platform/platform_ipc_fs.c

# Black-box E2E smoke suite against compiled release binary
e2e-smoke bin="target/shiv":
    python3 scripts/app_e2e_smoke.py --bin "{{bin}}"

# Run live upstream API contract checks (requires network access)
api-contract:
    blood test blood/shiv_api/live_contract.blood

# Check canonical headless screenshots against docs/assets baselines
check-screenshots bin="target/shiv":
    python3 scripts/check_screenshots.py --bin "{{bin}}" --baseline-dir docs/assets --render

# Activate tracked Git hooks (.githooks/pre-commit and .githooks/pre-push)
install-hooks:
    git config core.hooksPath .githooks

# Build the release desktop/CLI binary
build out="target/shiv":
    mkdir -p "$(dirname "{{out}}")"
    blood build shiv_ui.main --release -o "{{out}}"

# Run Shiv in release mode
run *args: build
    ./target/shiv {{args}}

# Render all 8 canonical Brass Noir headless GPU screenshots (1440x810)
screenshots out="docs/assets": build
    #!/usr/bin/env bash
    set -euo pipefail
    mkdir -p "{{out}}" target/shots
    scenes=(
        "shiv-complock:complock-brass"
        "shiv-browse:browse-brass"
        "shiv-installed:installed"
        "shiv-profiles:profiles"
        "shiv-profiles-share:profiles-share"
        "shiv-performance:gameinfo"
        "shiv-crosshair:crosshair"
        "shiv-settings:settings-theme-picker"
    )
    for pair in "${scenes[@]}"; do
        name="${pair%%:*}"
        scene="${pair##*:}"
        ./target/shiv --scene "$scene" --size 1440x810 --headless-render "target/shots/${name}.png" --frames 4
        cwebp -quiet -q 88 -m 6 "target/shots/${name}.png" -o "{{out}}/${name}.webp"
    done

# Hermetic Nix package build
nix-build:
    nix build .#shiv

# Differential CLI & on-disk parity oracle: Rust v0.34.0 vs Blood
diff-parity *args: (build "blood/target/shiv")
    python3 scripts/differential_parity.py {{args}}
