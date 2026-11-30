#!/usr/bin/env bash
# Write <file>.sha256 beside each file: the line sha256sum prints.
#
#   scripts/dist/checksum.sh <file>...

source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

[ $# -ge 1 ] || die "usage: checksum.sh <file>..."
for file in "$@"; do
    [ -f "$file" ] || die "no $file"
    write_sha256 "$file"
    cat "$file.sha256"
done
