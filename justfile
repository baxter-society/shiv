set shell := ["bash", "-euo", "pipefail", "-c"]
set positional-arguments := true

pkgs := "kv_parser vpk_parser source2 shiv_platform shiv_api shiv_core shiv_repair shiv_app shiv_ui shiv_tool"

# Run full Blood CI checks (run inside `nix develop`)
ci: check lint test guards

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
    if [ "$#" -eq 0 ]; then
        blood test {{pkgs}}
    else
        blood test "$@"
    fi

# Build and run the Blood-native repository guardrails CLI
guards *args:
    mkdir -p target
    blood build shiv_tool.main -o target/shiv-tool
    ./target/shiv-tool guards . {{args}}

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
