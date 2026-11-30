#!/usr/bin/env bash
# Fail unless a directory holds exactly the assets of a release, each with a
# .sha256 that is right.
#
#   scripts/dist/check-assets.sh [<directory>]

source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

V="$(workspace_version)"
dir="${1:-$OUT}"
[ -d "$dir" ] || die "no directory $dir"

# One shell pattern a line; each must match exactly one file.
expected() {
    local triple
    for triple in x86_64-unknown-linux-musl aarch64-unknown-linux-musl \
        aarch64-apple-darwin x86_64-apple-darwin; do
        echo "skpwright-$triple-v$V.tar.gz"
    done
    for triple in x86_64-pc-windows-msvc aarch64-pc-windows-msvc; do
        echo "skpwright-$triple-v$V.zip"
        echo "skpwright-c-$triple-v$V.zip"
    done
    for triple in x86_64-unknown-linux-gnu aarch64-unknown-linux-gnu \
        aarch64-apple-darwin x86_64-apple-darwin; do
        echo "skpwright-c-$triple-v$V.tar.gz"
    done
    echo "skpwright_${V}_amd64.deb"
    echo "skpwright_${V}_arm64.deb"
    echo "skpwright-$V-1.x86_64.rpm"
    echo "skpwright-$V-1.aarch64.rpm"
    echo "skpwright-$V.tgz"
    # The wheels, by maturin's names, and the source distribution.
    local wheel="skpwright-$V-cp310-abi3"
    echo "$wheel-*manylinux*_x86_64*.whl"
    echo "$wheel-*manylinux*_aarch64*.whl"
    echo "$wheel-*musllinux*_x86_64.whl"
    echo "$wheel-*musllinux*_aarch64.whl"
    echo "$wheel-*universal2*.whl"
    echo "$wheel-win_amd64.whl"
    echo "$wheel-win_arm64.whl"
    echo "skpwright-$V.tar.gz"
}

problems=0
problem() {
    echo "check-assets: $*" >&2
    problems=$((problems + 1))
}

cd "$dir"
matched=" "
while IFS= read -r pattern; do
    found=0
    for file in $pattern; do
        [ -f "$file" ] || continue
        found=$((found + 1))
        matched="$matched$file "
        if [ ! -f "$file.sha256" ]; then
            problem "$file has no .sha256"
        elif [ "$(cat "$file.sha256")" != "$(sha256_hex "$file")  $file" ]; then
            problem "$file.sha256 does not match $file"
        fi
    done
    [ "$found" -eq 1 ] || problem "$found files match $pattern, expected 1"
done < <(expected)

for file in *; do
    [ -e "$file" ] || continue
    case "$matched" in
        *" ${file%.sha256} "*) ;;
        *) problem "unexpected file: $file" ;;
    esac
done

[ "$problems" -eq 0 ] || die "$problems problem(s) with the assets in $dir"
echo "check-assets: every asset of $V is in $dir"
