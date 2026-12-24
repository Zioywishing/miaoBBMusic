set shell := ["bash", "-euo", "pipefail", "-c"]

default:
    @just --list

setup:
    test -f lim/Cargo.toml || git submodule update --init -- lim
    bun install --frozen-lockfile

fmt:
    bun run fmt
    cargo fmt

lint: setup
    bun run typecheck
    bun run lint
    bun x oxfmt --check app

check-isolation: setup
    @echo "Checking strict single-language (ts-signals) isolation..."
    @test -z "$(find . -maxdepth 4 -not -path '*/.git*' -not -path '*/target*' -not -path '*/node_modules*' \( -name '*.luau' -o -name '*mlua*' -o -name 'selene.toml' -o -name 'stylua.toml' -o -name 'rokit.toml' -o -name '.luaurc' -o -name 'lim_luau.yml' \))"
    @test ! -d lim/bindings/luau
    @test ! -d lim/bindings/lim-mlua
    @! grep -qE 'name = "(mlua|lim-mlua)"' Cargo.lock

dev: setup
    cargo run --features macos-metal

headless: setup
    cargo run

check: lint check-isolation
    cargo fmt --check
    cargo test --workspace
    cargo test --workspace --no-default-features
    cargo clippy --workspace --all-targets -- -D warnings
    cargo clippy --workspace --no-default-features --all-targets -- -D warnings
    RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps

web: setup
    ./shells/web/build-web.sh

serve: web
    python3 -m http.server 8080 --bind 127.0.0.1 --directory shells/web/dist

apk: setup
    ./shells/android/build-android-so.sh
    cd shells/android && ANDROID_HOME="${ANDROID_HOME:-$HOME/Library/Android/sdk}" "${GRADLE_BIN:-gradle}" clean assembleDebug
