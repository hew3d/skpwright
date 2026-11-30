#!/usr/bin/env bash
# Print the body of a release: release-notes.md with its variables filled.
# The variables are @VERSION@ (0.7.0), @TAG@ (v0.7.0), @REPOSITORY@
# (owner/name) and @DOWNLOAD_URL@ (what an asset's name is appended to, with
# its trailing slash). An HTML comment that starts at the beginning of a line
# is left out. Any other @NAME@ is an error.
#
#   scripts/dist/release-notes.sh [<tag>]

source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

V="$(workspace_version)"
TAG="${1:-v$V}"
REPOSITORY="${GITHUB_REPOSITORY:-hew3d/skpwright}"
url="https://github.com/$REPOSITORY/releases/download/$TAG/"

body="$(tr -d '\r' <"$DIST_SCRIPTS/release-notes.md" |
    sed '/^<!--/,/-->$/d' |
    sed -e "s|@VERSION@|$V|g" -e "s|@TAG@|$TAG|g" \
        -e "s|@REPOSITORY@|$REPOSITORY|g" -e "s|@DOWNLOAD_URL@|$url|g")"
if grep -q '@[A-Z_][A-Z_]*@' <<<"$body"; then
    die "release-notes.md uses a variable that is not defined: $(grep -o '@[A-Z_][A-Z_]*@' <<<"$body" | sort -u | tr '\n' ' ')"
fi
printf '%s\n' "$body"
