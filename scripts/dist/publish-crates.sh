#!/usr/bin/env bash
# Publish the three workspace crates to crates.io in dependency order: the
# core crate first, then the two that depend on it (skpwright-capi and
# skpwright-cli depend on nothing else of the workspace; Cargo.toml says so).
# skpwright-apigen is not published (publish = false).
# Built from the checkout of the tag. A version crates.io already has is a
# notice and the next crate goes on.
#
#   scripts/dist/publish-crates.sh
#
# Expects CARGO_REGISTRY_TOKEN, which rust-lang/crates-io-auth-action gets
# from the job's OIDC token (trusted publishing).

source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

[ $# -eq 0 ] || die "usage: publish-crates.sh"
V="$(workspace_version)"
need_tool cargo
cd "$ROOT"

for crate in skpwright skpwright-capi skpwright-cli; do
    if out="$(cargo publish -p "$crate" 2>&1)"; then
        echo "$out"
        notice "published $crate $V to crates.io"
    else
        echo "$out" >&2
        if grep -qiE 'already uploaded|already exists' <<<"$out"; then
            notice "$crate $V is already on crates.io; nothing to publish"
        else
            die "cargo publish of $crate failed"
        fi
    fi
done
