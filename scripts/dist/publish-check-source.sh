#!/usr/bin/env bash
# Fail unless the checkout is the commit the release's assets were built from.
# The assets are the draft's; the crates are built from the tag when the
# release is published, and the tag may have been moved in between.
# draft-release.sh records the built commit in the release's body as a line
# <!-- built-from: SHA -->. A body without that line is a notice and exit 0.
#
#   scripts/dist/publish-check-source.sh <tag>
#
# Needs gh with GH_TOKEN and GITHUB_REPOSITORY. The body is text anyone with
# write access can edit: only a 40-digit hex number is taken from it.

source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

[ $# -eq 1 ] && [ -n "$1" ] || die "usage: publish-check-source.sh <tag>"
TAG="$1"
: "${GITHUB_REPOSITORY:?GITHUB_REPOSITORY is not set}"
need_tool gh
need_tool git

body="$(gh release view "$TAG" --repo "$GITHUB_REPOSITORY" --json body --jq .body)"
recorded="$(printf '%s\n' "$body" | tr -d '\r' |
    sed -n 's/^<!-- built-from: \([0-9a-f]\{40\}\) -->[[:space:]]*$/\1/p' | sort -u)"
if [ -z "$recorded" ]; then
    notice "the release of $TAG does not record the commit it was built from; not compared"
    exit 0
fi
[[ "$recorded" =~ ^[0-9a-f]{40}$ ]] || die "the release of $TAG records more than one built commit"

head="$(git -C "$ROOT" rev-parse --verify 'HEAD^{commit}')"
[ "$recorded" = "$head" ] ||
    die "$TAG is at $head, but the release's assets were built from $recorded; was the tag moved?"
echo "publish-check-source: $TAG is at the commit the assets were built from, $head"
