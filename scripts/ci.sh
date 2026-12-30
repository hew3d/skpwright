#!/bin/sh
# The single definition of the CI pipeline. GitHub's workflow and
# scripts/ci-local.sh both run this file, so they cannot drift apart.
#
# Steps run in order and the first failure stops the run. The toolchain comes
# from rust-toolchain.toml, the Node tools from package-lock.json and the
# Python tools from tools/requirements.txt.
set -eu
cd "$(dirname "$0")/.."

CURRENT=none
trap 'rc=$?; if [ "$rc" -ne 0 ]; then echo "ci: FAILED at step: $CURRENT" >&2; fi; exit "$rc"' EXIT

step() {
  CURRENT=$1
  shift
  echo
  echo "==> $CURRENT"
  "$@"
}

# Install the pinned toolchain and its components. A no-op when present.
if command -v rustup >/dev/null 2>&1; then
  step "toolchain" rustup toolchain install --profile minimal
fi

step "cargo fmt" cargo fmt --all --check
step "clippy" cargo clippy --workspace --all-targets -- -D warnings
step "clippy (mutation)" cargo clippy --workspace --all-targets --features skpwright/mutation -- -D warnings
# skpwright-api-tests is excluded here: a workspace-wide build unifies the
# `unstable` feature on, which breaks its compile_fail doctests. It runs on its
# own below, where only the stable tier is built.
step "test" cargo test --workspace --release --exclude skpwright-api-tests
# The hostile inputs again, with the overflow checks and debug assertions that
# `release` leaves out ([profile.checked] in Cargo.toml).
step "test (checked)" cargo test -p skpwright --features unstable --profile checked --test robustness --test deep_nesting
step "test (mutation)" cargo test --release -p skpwright --features mutation --test mutation --test mutation_builds
# The release rules are tested only in a release build, where their module is
# compiled. The workspace test above runs the other 62 of them; this step adds
# every_rule_is_asked, which needs the mutation feature.
step "test (mutation, release rules)" cargo test --release -p skpwright --features mutation --lib release::tests::archive_releases

# Single-package runs: only these leave `unstable` off, so only they prove the
# stable tier.
step "clippy (stable lib)" cargo clippy -p skpwright --lib -- -D warnings
step "test (api-tests)" cargo test --release -p skpwright-api-tests
step "api table" cargo run --release -p skpwright-apigen -- check
rm -rf target/corpus-json
step "corpus as JSON" cargo run --release -p skpwright --features unstable --example json_documents -- corpus target/corpus-json
step "json schema" cargo run --release -p skpwright-apigen -- validate target/corpus-json crates/skpwright/tests/json_fixtures
step "check (capi)" cargo check -p skpwright-capi
# The script links the static library as cc does, which Windows does not.
case "$(uname)" in
  Linux | Darwin) step "C programs" ./scripts/capi-test.sh ;;
  *)
    echo
    echo "ci: C programs skipped on $(uname) (Linux and macOS only)"
    ;;
esac
step "doc" env RUSTDOCFLAGS="-D warnings" cargo doc --no-deps -p skpwright

# cargo-semver-checks, pinned; installed once into SKPWRIGHT_CI_TOOLS (not the
# cargo bin directory, which holds rustup's proxies). The baseline is the
# newest release on crates.io.
SEMVER_CHECKS_VERSION=0.52.0
SKPWRIGHT_CI_TOOLS=${SKPWRIGHT_CI_TOOLS:-${XDG_CACHE_HOME:-$HOME/.cache}/skpwright-ci-tools}
PATH="$SKPWRIGHT_CI_TOOLS/bin:$PATH"
if ! cargo semver-checks --version 2>/dev/null | grep -q " $SEMVER_CHECKS_VERSION"; then
  step "install cargo-semver-checks" cargo install --locked --version "$SEMVER_CHECKS_VERSION" --root "$SKPWRIGHT_CI_TOOLS" cargo-semver-checks
fi
step "semver" cargo semver-checks -p skpwright --default-features

# scripts/verify.sh needs Node (the Kaitai compiler) and Python (kaitaistruct);
# CI runs it on Linux only.
if [ "$(uname)" = "Linux" ]; then
  step "npm ci" npm ci
  if [ ! -x .venv/bin/python ]; then
    step "python venv" python3 -m venv .venv
  fi
  step "pip install" .venv/bin/python -m pip install --quiet -r tools/requirements.txt
  step "panic sites" python3 tools/panic_sites.py
  step "verify" ./scripts/verify.sh
else
  echo
  echo "ci: verify stage skipped on $(uname) (Linux only)"
fi

CURRENT=none
echo
echo "ci: all steps passed"
