set shell := ["bash", "-euo", "pipefail", "-c"]
set positional-arguments := true

# Run all local CI checks
ci: scripts fmt clippy test

# Run Python script unit tests and repository guards
scripts:
    python3 -m unittest discover -s scripts -p 'test_*.py'
    python3 scripts/check_dep_budget.py
    python3 scripts/check_pak_occupancy.py
    python3 scripts/check_guards.py

# Check formatting
fmt:
    cargo fmt --all --check

# Apply formatting
fmt-fix:
    cargo fmt --all

# Lint with Clippy (defaults to --workspace; pass e.g. `-p shiv-core` to scope)
clippy *args:
    #!/usr/bin/env bash
    set -euo pipefail
    if [ "$#" -eq 0 ]; then
        cargo clippy --locked --workspace --all-targets -- -D warnings
    else
        cargo clippy --locked "$@" --all-targets -- -D warnings
    fi

# Run tests (uses cargo-nextest when installed; defaults to --workspace)
test *args:
    #!/usr/bin/env bash
    set -euo pipefail
    if [ "$#" -eq 0 ]; then
        if command -v cargo-nextest >/dev/null 2>&1; then
            cargo nextest run --locked --workspace --no-tests=pass
            cargo test --locked --workspace --doc
        else
            cargo test --locked --workspace
        fi
    else
        if command -v cargo-nextest >/dev/null 2>&1; then
            cargo nextest run --locked --no-tests=pass "$@"
        else
            cargo test --locked "$@"
        fi
    fi

# Refresh canonical Brass Noir showcase screenshots (pass `--all-themes` for local theme variants)
screenshots *args:
    cargo build --locked --profile dev-fast -p shiv-rune
    python3 scripts/capture_screenshots.py --bin target/dev-fast/shiv {{args}}

# Render an automated feature demo video into target/demos/ (requires uv + ffmpeg)
demo *args:
    cargo build --locked --profile dev-fast -p shiv-rune
    LD_LIBRARY_PATH="${LD_LIBRARY_PATH:+${LD_LIBRARY_PATH}:}${NIX_LD_LIBRARY_PATH:-}" uv run scripts/record_demos.py --bin target/dev-fast/shiv {{args}}

# Capture seekable 2x HiDPI raw clips for the Remotion showcase into video/public/captures/
capture-clips *args:
    cargo build --locked --profile dev-fast -p shiv-rune
    python3 scripts/capture_demo_clips.py --bin target/dev-fast/shiv {{args}}

# Render the full 2.5D Remotion launch showcase (target/demos/shiv-showcase.mp4 + .webm)
showcase *args:
    #!/usr/bin/env bash
    set -euo pipefail
    if [ ! -f video/public/captures/manifest.json ]; then
        just capture-clips
    fi
    mkdir -p target/demos
    (cd video && LD_LIBRARY_PATH="${LD_LIBRARY_PATH:+${LD_LIBRARY_PATH}:}${NIX_LD_LIBRARY_PATH:-}" npx remotion render src/index.ts ShivShowcase ../target/demos/shiv-showcase.mp4 --codec=h264 --crf=16 {{args}})
    ffmpeg -hide_banner -loglevel error -y -i target/demos/shiv-showcase.mp4 \
        -c:v libvpx-vp9 -crf 26 -b:v 0 -row-mt 1 -deadline good -cpu-used 2 \
        -pix_fmt yuv420p -colorspace bt709 -color_primaries bt709 -color_trc bt709 \
        target/demos/shiv-showcase.webm

# Run the desktop app in release mode
run *args:
    cargo run --release -p shiv-rune -- {{args}}
