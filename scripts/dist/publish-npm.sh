#!/usr/bin/env bash
# Publish the release's npm tarball, skpwright-<version>.tgz, which was built
# by pack-npm.sh and is taken as it is. Trusted publishing: npm exchanges the
# job's OIDC token for a publish right, so no token is stored. That needs npm
# 11.5.1 or later and Node 22.14 or later. A version the registry already has
# is a notice and exit 0.
#
#   scripts/dist/publish-npm.sh <tarball>

source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

# version_at_least <found> <wanted>: true when found is not below wanted.
version_at_least() {
    [ "$(printf '%s\n%s\n' "$2" "$1" | sort -V | head -1)" = "$2" ]
}

[ $# -eq 1 ] || die "usage: publish-npm.sh <tarball>"
tarball="$1"
V="$(workspace_version)"
NAME=skpwright
[ "$(basename "$tarball")" = "$NAME-$V.tgz" ] || die "expected $NAME-$V.tgz, got $(basename "$tarball")"
[ -f "$tarball" ] || die "no $tarball"
need_tool npm
need_tool node

npm_version="$(npm --version)"
version_at_least "$npm_version" 11.5.1 ||
    die "npm $npm_version is older than 11.5.1, which trusted publishing needs"
node_version="$(node --version | sed 's/^v//')"
version_at_least "$node_version" 22.14.0 ||
    die "Node $node_version is older than 22.14.0, which trusted publishing needs"

# npm view prints the version when the registry has it and nothing when not.
on_registry="$(npm view "$NAME@$V" version 2>/dev/null || true)"
if [ "$on_registry" = "$V" ]; then
    notice "$NAME $V is already on npm; nothing to publish"
    exit 0
fi

if out="$(npm publish "$tarball" --access public 2>&1)"; then
    echo "$out"
    notice "published $NAME $V to npm"
else
    echo "$out" >&2
    if grep -qiE 'previously published|cannot publish over' <<<"$out"; then
        notice "$NAME $V is already on npm; nothing to publish"
        exit 0
    fi
    die "npm publish of $NAME $V failed"
fi
