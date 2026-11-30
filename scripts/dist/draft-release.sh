#!/usr/bin/env bash
# Create the one draft release of a tag and attach every asset. Run again for
# the same tag, it updates that draft's assets and leaves its title and body,
# which may have been edited. It never touches a published release. Run by
# release.yml; needs gh with GH_TOKEN and GITHUB_REPOSITORY.
#
# The body ends with a hidden line, <!-- built-from: SHA -->, naming the commit
# of the checkout the assets were built from; publish-check-source.sh compares
# it with the tag before publishing. A run that updates the draft replaces
# that line and keeps the rest of the body.
#
#   scripts/dist/draft-release.sh <tag> [<directory>]

source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

[ $# -ge 1 ] && [ -n "$1" ] || die "usage: draft-release.sh <tag> [<directory>]"
TAG="$1"
dir="${2:-$OUT}"
need_tool gh
need_tool git
: "${GITHUB_REPOSITORY:?GITHUB_REPOSITORY is not set}"

"$BASH" "$DIST_SCRIPTS/check-version.sh" "$TAG"
"$BASH" "$DIST_SCRIPTS/check-assets.sh" "$dir"
make_stage
"$BASH" "$DIST_SCRIPTS/release-notes.sh" "$TAG" >"$STAGE/notes.md"
built="$(git -C "$ROOT" rev-parse --verify 'HEAD^{commit}')"
[[ "$built" =~ ^[0-9a-f]{40}$ ]] || die "could not read the commit of the checkout"
marker="<!-- built-from: $built -->"

# A draft has no tag address to look it up by, so the list is searched.
drafts="$(gh api --paginate "repos/$GITHUB_REPOSITORY/releases" \
    --jq ".[] | select(.tag_name == \"$TAG\") | .draft")"
case "$drafts" in
    "")
        printf '\n%s\n' "$marker" >>"$STAGE/notes.md"
        gh release create "$TAG" --repo "$GITHUB_REPOSITORY" --draft --verify-tag \
            --title "Skpwright $TAG" --notes-file "$STAGE/notes.md" "$dir"/*
        notice "draft release created for $TAG"
        ;;
    true)
        gh release upload "$TAG" --repo "$GITHUB_REPOSITORY" --clobber "$dir"/*
        # After the upload: if this fails, the old line stays and publishing
        # refuses a tag that moved.
        body="$(gh release view "$TAG" --repo "$GITHUB_REPOSITORY" --json body --jq .body)"
        body="$(printf '%s\n' "$body" |
            sed '/^<!-- built-from: [0-9a-f]\{40\} -->[[:space:]]*$/d')"
        printf '%s\n\n%s\n' "$body" "$marker" >"$STAGE/body.md"
        gh release edit "$TAG" --repo "$GITHUB_REPOSITORY" --notes-file "$STAGE/body.md"
        notice "the draft release of $TAG exists; its assets were replaced"
        ;;
    false) die "$TAG is already published" ;;
    *) die "$TAG has more than one release; delete all but one draft" ;;
esac
