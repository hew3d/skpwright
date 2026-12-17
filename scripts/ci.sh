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
step "test" cargo test --workspace --release
step "test (mutation)" cargo test --release -p skpwright --features mutation --test mutation --test mutation_builds

# scripts/verify.sh needs Node (the Kaitai compiler) and Python (kaitaistruct);
# CI runs it on Linux only.
if [ "$(uname)" = "Linux" ]; then
  step "npm ci" npm ci
  if [ ! -x .venv/bin/python ]; then
    step "python venv" python3 -m venv .venv
  fi
  step "pip install" .venv/bin/python -m pip install --quiet -r tools/requirements.txt
  step "verify" ./scripts/verify.sh
else
  echo
  echo "ci: verify stage skipped on $(uname) (Linux only)"
fi

CURRENT=none
echo
echo "ci: all steps passed"
