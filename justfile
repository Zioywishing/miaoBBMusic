set shell := ["bash", "-euo", "pipefail", "-c"]
set positional-arguments

default:
    @just --list

setup:
    bun install --frozen-lockfile

# Run the native desktop client. Extra arguments go to the app.
dev *args: setup
    cargo +1.95.0 run --locked --bin miaobili-lim -- "$@"

# Render local fixtures without a window or a real account.
headless *args: setup
    mkdir -p "$(dirname -- "${1:-artifacts/home.png}")"
    cargo +1.95.0 run --locked --features fixtures --bin miaobili-lim -- --fixture --screenshot "${1:-artifacts/home.png}" "${@:2}"

fmt: setup
    bun run fmt
    cargo +1.95.0 fmt --all

lint: setup
    bun run typecheck
    bun run lint
    bun x oxfmt --check app

check-isolation:
    python3 -B tests/refactor/ownership.py --check
    @test -z "$(find . \( -name .git -o -name target -o -name node_modules -o -name artifacts \) -prune -o \( -name '*.luau' -o -name '*mlua*' -o -name 'selene.toml' -o -name 'stylua.toml' -o -name 'rokit.toml' -o -name '.luaurc' -o -name 'lim_luau.yml' \) -print -quit)"
    @test ! -d lim/bindings/luau && test ! -d lim/bindings/lim-mlua
    @test -f Cargo.lock && test -f lim/Cargo.lock
    @! grep -Eq '^name = "(mlua|lim-mlua)"' Cargo.lock
    @! grep -Eq '^name = "(mlua|lim-mlua)"' lim/Cargo.lock

check: lint check-isolation
    bun test ./app
    python3 -B -m unittest discover -s tests
    cargo +1.95.0 test --locked --workspace --features fixtures
    bash extensions/tests/mbx/run.sh

# Validate the pinned framework independently from the client.
check-lim:
    cd lim && cargo +1.95.0 test --locked --workspace
    cd lim && cargo +1.95.0 test --locked -p lim-ui-core --features profiling,ganesh
    cd lim && cargo +1.95.0 clippy --locked --workspace --all-targets -- -D warnings
    cd lim && cargo +1.95.0 clippy --locked -p lim-ui-core --all-targets --features profiling,ganesh -- -D warnings
    cd lim && RUSTDOCFLAGS="-D warnings" cargo +1.95.0 doc --locked --workspace --no-deps
    cd lim/bindings/js && bun install --frozen-lockfile && bun run fmt:check && bun run lint && bun run typecheck && bun test

# Linux, Android SDK/NDK and the Android test dependencies documented in extensions/mbx.
check-mbx: setup
    bash extensions/tests/mbx/run.sh
    bash extensions/tests/mbx/graph.sh
    python3 -B extensions/mbx/pack_tests/run.py
    python3 -B extensions/examples/video/test.py
    bash extensions/examples/interpolation/test.sh

apk variant="debug": setup
    ./shells/android/build-android.sh "$1"

sign:
    ./shells/android/sign-release.sh

verify apk:
    ./shells/android/sign-release.sh --verify "$1"

sign-beta *args:
    ./shells/android/sign-beta.sh "$@"

verify-beta apk:
    ./shells/android/sign-beta.sh --verify "$1"

sdk output="artifacts/miaobili-mbx-sdk.tar.gz":
    ./extensions/build-sdk.sh "$1"
