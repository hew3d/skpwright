#!/usr/bin/env bash
# Try a C archive the way a user would: unpack it, build examples/smoke.c with
# the flags pkg-config gives and nothing else, run it with no library search
# path in the environment, convert a corpus file in memory, and have the tool
# verify the result. Then link the static library with the libraries of
# Libs.private and run that too. Linux and macOS; the archive must be for this
# host.
#
#   scripts/dist/smoke-capi.sh [<archive>]
#
# SKPWRIGHT_BIN names the tool that verifies; without it one is built.

source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

V="$(workspace_version)"
archive="${1:-$OUT/skpwright-c-$(host_triple)-v$V.tar.gz}"
[ -f "$archive" ] || die "no $archive"
need_tool pkg-config
cc="${CC:-cc}"
need_tool "$cc"

tool="${SKPWRIGHT_BIN:-}"
if [ -z "$tool" ]; then
    (cd "$ROOT" && cargo build --locked --release -p skpwright-cli)
    tool="$TARGET_DIR/release/skpwright"
fi

make_stage
mkdir "$STAGE/unpacked" "$STAGE/work"
tar -xzf "$archive" -C "$STAGE/unpacked"
prefix="$STAGE/unpacked"
cmp "$prefix/skpwright.schema.json" "$ROOT/api/skpwright.schema.json" ||
    die "the archive lacks the JSON schema"

# Only the unpacked archive is searched.
export PKG_CONFIG_PATH="$prefix"
export PKG_CONFIG_LIBDIR="$prefix"
[ "$(pkg-config --modversion skpwright)" = "$V" ] || die "skpwright.pc is not at $V"
flags="$(pkg-config --cflags --libs skpwright)"
echo "pkg-config --cflags --libs: $flags"

source_file="$ROOT/crates/skpwright-capi/examples/smoke.c"
input="$ROOT/corpus/2017/box.skp"

run_and_verify() { # <program> <output>
    # What the program finds, it finds by what was linked into it.
    (
        unset LD_LIBRARY_PATH DYLD_LIBRARY_PATH DYLD_FALLBACK_LIBRARY_PATH
        "$1" "$input" "$2"
    ) >"$STAGE/work/run.log" || die "$1 failed"
    grep -E '^(library|source|wrote):' "$STAGE/work/run.log"
    grep -qx "library:       $V" "$STAGE/work/run.log" || die "the library is not $V"
    "$tool" verify "$2" || die "the tool rejects $2"
}

# $flags is a list of words.
# shellcheck disable=SC2086
"$cc" "$source_file" -o "$STAGE/work/smoke-shared" $flags
run_and_verify "$STAGE/work/smoke-shared" "$STAGE/work/shared.skp"

# -lskpwright links the shared library where both are present, so the static
# one is named by its path.
private="$(sed -n 's/^Libs\.private: //p' "$prefix/skpwright.pc")"
# shellcheck disable=SC2086
"$cc" "$source_file" -o "$STAGE/work/smoke-static" \
    $(pkg-config --cflags skpwright) "$prefix/lib/libskpwright.a" $private
run_and_verify "$STAGE/work/smoke-static" "$STAGE/work/static.skp"

echo "smoke-capi: $(basename "$archive") passed, shared and static"
