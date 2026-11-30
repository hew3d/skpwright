# Shared by the release scripts; sourced, never run.
#
# The scripts run under bash on Linux, macOS (bash 3.2, BSD tools) and
# Windows (Git Bash), from any directory. Assets go to target/dist-out/.

set -euo pipefail

DIST_SCRIPTS="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# SKPWRIGHT_DIST_ROOT points the version check at a copy of the manifests.
ROOT="${SKPWRIGHT_DIST_ROOT:-$(cd "$DIST_SCRIPTS/../.." && pwd)}"
TARGET_DIR="${CARGO_TARGET_DIR:-$ROOT/target}"
OUT="$ROOT/target/dist-out"

die() {
    echo "error: $*" >&2
    exit 1
}

# A message that GitHub Actions also shows on the run's summary page.
notice() {
    if [ -n "${GITHUB_ACTIONS:-}" ]; then
        echo "::notice::$*"
    else
        echo "notice: $*"
    fi
}

need_tool() {
    command -v "$1" >/dev/null 2>&1 || die "$1 was not found on PATH"
}

# toml_value <file> <table> <key>: the string value of a key of one table.
toml_value() {
    tr -d '\r' <"$1" | awk -v table="[$2]" -v key="$3" '
        /^\[/ { inside = ($0 == table) }
        inside && $1 == key && $2 == "=" {
            if (match($0, /"[^"]*"/)) print substr($0, RSTART + 1, RLENGTH - 2)
            exit
        }'
}

workspace_version() {
    local v
    v="$(toml_value "$ROOT/Cargo.toml" workspace.package version)"
    [ -n "$v" ] || die "Cargo.toml names no workspace version"
    echo "$v"
}

host_triple() {
    rustc -vV | tr -d '\r' | sed -n 's/^host: //p'
}

# The triple of the tool built for this host: static musl on Linux.
default_tool_triple() {
    host_triple | sed 's/-unknown-linux-gnu$/-unknown-linux-musl/'
}

is_windows_triple() {
    case "$1" in *-pc-windows-*) return 0 ;; *) return 1 ;; esac
}

# True when a binary built for the triple runs on this host as it is.
runs_here() {
    local host
    host="$(host_triple)"
    [ "$1" = "$host" ] && return 0
    case "$1" in
        *-linux-musl) [ "${1%-musl}" = "${host%-gnu}" ] ;;
        *) return 1 ;;
    esac
}

# Windows builds link the C runtime statically, so nothing has to be
# installed beside what they produce.
set_target_rustflags() {
    case "$1" in
        *-pc-windows-msvc)
            export RUSTFLAGS="${RUSTFLAGS:-} -C target-feature=+crt-static"
            ;;
    esac
}

sha256_hex() {
    if command -v sha256sum >/dev/null 2>&1; then
        sha256sum <"$1" | cut -d' ' -f1
    else
        shasum -a 256 <"$1" | cut -d' ' -f1
    fi
}

# write_sha256 <file>: <file>.sha256 holding the line sha256sum prints for the
# bare file name. The line is composed here because sha256sum on Windows marks
# the name with an asterisk.
write_sha256() {
    local hex
    hex="$(sha256_hex "$1")"
    [ "${#hex}" -eq 64 ] || die "could not hash $1"
    printf '%s  %s\n' "$hex" "$(basename "$1")" >"$1.sha256"
}

# pack_dir <directory> <archive>: the directory's contents at the archive's top
# level, as a .tar.gz or a .zip according to the archive's name.
pack_dir() {
    local dir="$1" archive="$2" abs
    mkdir -p "$(dirname "$archive")"
    abs="$(cd "$(dirname "$archive")" && pwd)/$(basename "$archive")"
    rm -f "$abs"
    case "$abs" in
        *.tar.gz)
            # COPYFILE_DISABLE keeps macOS tar from adding ._ entries.
            (cd "$dir" && COPYFILE_DISABLE=1 tar -czf - -- *) >"$abs"
            ;;
        *.zip)
            if command -v zip >/dev/null 2>&1; then
                (cd "$dir" && zip -q -r -X "$abs" .)
            elif command -v 7z >/dev/null 2>&1; then
                if command -v cygpath >/dev/null 2>&1; then abs="$(cygpath -w "$abs")"; fi
                (cd "$dir" && 7z a -tzip -bso0 -bsp0 "$abs" -- *)
            else
                die "neither zip nor 7z was found on PATH"
            fi
            ;;
        *) die "unknown archive type: $archive" ;;
    esac
}

# A scratch directory in STAGE, removed when the script exits.
STAGE=""
make_stage() {
    STAGE="$(mktemp -d "${TMPDIR:-/tmp}/skpwright-dist.XXXXXX")"
    trap 'rm -rf "$STAGE"' EXIT
}
