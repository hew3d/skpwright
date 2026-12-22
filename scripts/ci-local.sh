#!/bin/sh
# Run the CI pipeline (scripts/ci.sh) on a clean copy of a commit: on Linux in
# a container, and on a Mac over ssh. Uncommitted changes are not tested.
#
#   scripts/ci-local.sh [--linux-only | --mac-only] [<commit>]
#
# SKPWRIGHT_CI_MAC   ssh destination of a Mac; the macOS run is skipped if unset.
# CONTAINER_ENGINE   podman or docker; default: podman, else docker.
set -u
cd "$(dirname "$0")/.."

want_linux=1
want_mac=1
rev=HEAD
for a in "$@"; do
  case $a in
    --linux-only) want_mac=0 ;;
    --mac-only) want_linux=0 ;;
    -*) echo "usage: $0 [--linux-only | --mac-only] [<commit>]" >&2; exit 2 ;;
    *) rev=$a ;;
  esac
done

commit=$(git rev-parse --verify "$rev^{commit}") || exit 2
if [ -n "$(git status --porcelain)" ]; then
  echo "WARNING: the working tree has uncommitted changes; they are NOT tested." >&2
  echo "WARNING: only commit ${commit} is tested." >&2
fi
echo "ci-local: testing commit $commit"

tmp=$(mktemp -d "${TMPDIR:-/tmp}/skpwright-ci.XXXXXX") || exit 2
cleanup() {
  rm -rf "$tmp" 2>/dev/null || echo "ci-local: could not remove $tmp (root-owned files from a rootful container?)" >&2
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
# One archive, checked once. -m on extraction stamps files with the extraction
# time: a persistent target volume must never see sources older than its builds.
git archive -o "$tmp/src.tar" "$commit" || { echo "ci-local: git archive failed" >&2; exit 2; }
mkdir "$tmp/linux"

linux=skipped
mac=skipped

if [ "$want_linux" = 1 ]; then
  engine=${CONTAINER_ENGINE:-}
  if [ -z "$engine" ]; then
    if command -v podman >/dev/null 2>&1; then engine=podman
    elif command -v docker >/dev/null 2>&1; then engine=docker
    fi
  fi
  if [ -z "$engine" ]; then
    echo "ci-local: neither podman nor docker is installed" >&2
    linux=fail
  else
    echo "ci-local: Linux run in a container ($engine)"
    if tar -xm -C "$tmp/linux" -f "$tmp/src.tar" \
       && "$engine" build -q -t skpwright-ci -f "$tmp/linux/scripts/ci/Containerfile" "$tmp/linux/scripts/ci" >/dev/null \
       && "$engine" run --rm \
            -v "$tmp/linux:/work:Z" \
            -v skpwright-ci-rustup:/opt/rustup \
            -v skpwright-ci-registry:/opt/cargo/registry \
            -v skpwright-ci-git:/opt/cargo/git \
            -v skpwright-ci-target:/cache/target \
            -v skpwright-ci-tools:/cache/tools \
            -e SKPWRIGHT_CI_TOOLS=/cache/tools \
            -e CARGO_TARGET_DIR=/cache/target \
            -e CARGO_TERM_COLOR=always \
            skpwright-ci sh scripts/ci.sh
    then linux=pass
    else linux=fail
    fi
  fi
fi

if [ "$want_mac" = 1 ]; then
  if [ -z "${SKPWRIGHT_CI_MAC:-}" ]; then
    echo "ci-local: macOS run skipped (SKPWRIGHT_CI_MAC is unset)"
  else
    echo "ci-local: macOS run on $SKPWRIGHT_CI_MAC"
    if ssh "$SKPWRIGHT_CI_MAC" '
         d=$(mktemp -d "${TMPDIR:-/tmp}/skpwright-ci.XXXXXX") || exit 1
         trap "rm -rf \"$d\"" EXIT
         tar -xm -C "$d" || exit 1
         cd "$d" || exit 1
         exec_rc=0
         "${SHELL:-/bin/sh}" -l -c "
           for v in \$(env | sed -n \"s/^\\(SKPWRIGHT_[A-Za-z0-9_]*\\)=.*/\\1/p\") RUSTFLAGS RUSTDOCFLAGS RUSTUP_TOOLCHAIN CARGO_TARGET_DIR CARGO_BUILD_TARGET; do unset \$v; done
           CARGO_TERM_COLOR=always sh scripts/ci.sh" || exec_rc=$?
         exit $exec_rc' < "$tmp/src.tar"
    then mac=pass
    else mac=fail
    fi
  fi
fi

echo
echo "Linux: $linux"
echo "macOS: $mac"
if [ "$linux" = skipped ] && [ "$mac" = skipped ]; then
  echo "ci-local: nothing was tested" >&2
  exit 3
fi
[ "$linux" != fail ] && [ "$mac" != fail ]
