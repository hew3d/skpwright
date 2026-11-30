#!/usr/bin/env bash
# Write one rendered file into a package repository (the Homebrew tap or the
# Scoop bucket) as one commit on its main branch, and push it. Only that path
# changes; the rest of the repository stays as it is. Run again with the same
# content, it finds nothing to commit and exits 0. When main already holds a
# newer version (an older release's job run again, or a backport), it writes
# nothing, prints a notice and exits 0; the same version with other content is
# written. The file is a Homebrew formula (.rb) or a Scoop manifest (.json),
# and versions are numbers joined by dots. A file on main whose version cannot
# be read fails the run.
#
#   scripts/dist/publish-repo.sh <owner/repo> <path-in-repo> <rendered-file> <version>
#
# Reads PACKAGES_TOKEN (contents write on the repository) and the commit's
# identity from PUBLISH_GIT_NAME and PUBLISH_GIT_EMAIL. With no token it
# prints a notice and exits 0: the channel is skipped, the others go on.
# PUBLISH_BASE_URL replaces https://github.com with a local path (tests).

source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

# file_version <name-in-repo> <file>: the one version the file states.
file_version() {
    local pattern found
    case "$1" in
        *.rb) pattern='s/^  version "\([^"]*\)"$/\1/p' ;;
        *.json) pattern='s/^[[:space:]]*"version"[[:space:]]*:[[:space:]]*"\([^"]*\)",\{0,1\}$/\1/p' ;;
        *) die "no way to read a version from $1" ;;
    esac
    found="$(tr -d '\r' <"$2" | sed -n "$pattern")"
    is_version "$found" || return 1
    echo "$found"
}

# is_version <text>: numbers joined by dots, on one line.
is_version() {
    [[ "$1" =~ ^[0-9]+(\.[0-9]+)*$ ]]
}

# version_newer <a> <b>: true when a is above b, compared number by number; a
# missing number counts as 0.
version_newer() {
    local -a a b
    local i x y
    IFS=. read -r -a a <<<"$1"
    IFS=. read -r -a b <<<"$2"
    for ((i = 0; i < ${#a[@]} || i < ${#b[@]}; i++)); do
        x=$((10#${a[i]:-0}))
        y=$((10#${b[i]:-0}))
        [ "$x" -eq "$y" ] || { [ "$x" -gt "$y" ]; return; }
    done
    return 1
}

[ $# -eq 4 ] || die "usage: publish-repo.sh <owner/repo> <path-in-repo> <rendered-file> <version>"
repo="$1"
path="$2"
file="$3"
version="$4"
case "$repo" in */*) ;; *) die "not an owner/repo name: $repo" ;; esac

if [ -z "${PACKAGES_TOKEN:-}" ]; then
    notice "PACKAGES_TOKEN is not set; $repo was not updated with $path"
    exit 0
fi
: "${PUBLISH_GIT_NAME:?PUBLISH_GIT_NAME is not set}"
: "${PUBLISH_GIT_EMAIL:?PUBLISH_GIT_EMAIL is not set}"
[ -f "$file" ] || die "no $file"
is_version "$version" || die "not a version of numbers joined by dots: $version"
need_tool git

base="${PUBLISH_BASE_URL:-https://x-access-token:$PACKAGES_TOKEN@github.com}"
make_stage
tree="$STAGE/repo"
git clone --quiet "$base/$repo.git" "$tree"
# The token stays in the push URL only, not in the clone's configuration.
git -C "$tree" remote set-url origin "https://github.com/$repo.git"
# Work from main, whatever the repository's default branch is. A repository
# with no refs at all is empty, and the first commit makes its main. One with
# refs but no main is refused: a new main there would start from the default
# branch's files, which the clone has checked out.
if git -C "$tree" rev-parse --quiet --verify refs/remotes/origin/main >/dev/null; then
    git -C "$tree" checkout --quiet -B main refs/remotes/origin/main
else
    refs="$(git -C "$tree" for-each-ref)"
    [ -z "$refs" ] ||
        die "$repo is not empty and has no main branch; nothing was written"
    git -C "$tree" symbolic-ref HEAD refs/heads/main
fi

if [ -e "$tree/$path" ]; then
    held="$(file_version "$path" "$tree/$path")" ||
        die "cannot read the version of $path on the main branch of $repo; nothing was written"
    if version_newer "$held" "$version"; then
        notice "$repo holds $path at $held, which is newer than $version; nothing to publish"
        exit 0
    fi
fi

mkdir -p "$tree/$(dirname "$path")"
cp "$file" "$tree/$path"
git -C "$tree" add -- "$path"
if git -C "$tree" diff --cached --quiet; then
    notice "$repo already holds this $path; nothing to publish"
    exit 0
fi
git -C "$tree" \
    -c user.name="$PUBLISH_GIT_NAME" -c user.email="$PUBLISH_GIT_EMAIL" \
    commit --quiet -m "chore(packaging): skpwright $version"
git -C "$tree" push --quiet "$base/$repo.git" HEAD:main
notice "published skpwright $version to $repo as $path"
