#!/usr/bin/env bash
# Tests of check-version.sh: copies of the real manifests, first made to agree
# on a version that is ready to tag, then broken one place at a time.

source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

make_stage
V="$(workspace_version)"
BAD=9.9.9
FILES="Cargo.toml Cargo.lock
crates/skpwright/Cargo.toml crates/skpwright-cli/Cargo.toml
crates/skpwright-capi/Cargo.toml crates/skpwright-apigen/Cargo.toml
bindings/wasm/Cargo.toml bindings/wasm/Cargo.lock
bindings/python/Cargo.toml bindings/python/Cargo.lock
bindings/python/pyproject.toml"
failed=0
passed=0

fixture() {
    local file
    rm -rf "$STAGE/fx"
    for file in $FILES; do
        mkdir -p "$STAGE/fx/$(dirname "$file")"
        cp "$ROOT/$file" "$STAGE/fx/$file"
    done
    printf '# Changelog\n\n## [%s] (2000-01-01)\n\n## [0.0.1] (1999-01-01)\n' "$V" \
        >"$STAGE/fx/CHANGELOG.md"
}

# edit <file> <sed script>: fails the test run if the file does not change.
edit() {
    sed "$2" "$STAGE/fx/$1" >"$STAGE/edited"
    if cmp -s "$STAGE/edited" "$STAGE/fx/$1"; then
        die "the edit \"$2\" changes nothing in $1"
    fi
    cp "$STAGE/edited" "$STAGE/fx/$1"
}

# check <pass|fail> <name> [<tag>]
check() {
    local want="$1" name="$2" got=pass
    SKPWRIGHT_DIST_ROOT="$STAGE/fx" "$BASH" "$DIST_SCRIPTS/check-version.sh" "${3:-}" \
        >"$STAGE/log" 2>&1 || got=fail
    if [ "$got" = "$want" ]; then
        passed=$((passed + 1))
        echo "ok    $name ($got)"
    else
        failed=$((failed + 1))
        echo "FAIL  $name: wanted $want, got $got"
        cat "$STAGE/log"
    fi
}

fixture
check pass "agreeing files, matching tag" "v$V"
check pass "agreeing files, no tag"
check fail "tag of another version" "v$BAD"
check fail "tag without the v" "$V"

fixture
edit CHANGELOG.md "s/^## \[$V\].*/## [Unreleased]/"
check fail "newest heading Unreleased, with a tag" "v$V"
check pass "newest heading Unreleased, no tag"

fixture
edit CHANGELOG.md "s/^## \[$V\]/## [$BAD]/"
check fail "newest heading of another version, with a tag" "v$V"
check fail "newest heading of another version, no tag"

fixture
edit Cargo.toml "s/^version = \"$V\"/version = \"$BAD\"/"
check fail "workspace version alone"

for file in crates/skpwright-cli/Cargo.toml crates/skpwright-capi/Cargo.toml \
    bindings/wasm/Cargo.toml bindings/python/Cargo.toml; do
    fixture
    edit "$file" "/^skpwright *=.*path/s/version = \"$V\"/version = \"$BAD\"/"
    check fail "pin in $file"
done

fixture
edit crates/skpwright-apigen/Cargo.toml '/^publish = false$/d'
check fail "apigen open to publishing"

for file in bindings/wasm/Cargo.toml bindings/python/Cargo.toml bindings/python/pyproject.toml; do
    fixture
    edit "$file" "s/^version = \"$V\"/version = \"$BAD\"/"
    check fail "version in $file"
done

# A version bump that did not relock: one lock entry left behind.
for pair in Cargo.lock:skpwright Cargo.lock:skpwright-cli Cargo.lock:skpwright-capi \
    Cargo.lock:skpwright-apigen \
    bindings/wasm/Cargo.lock:skpwright bindings/wasm/Cargo.lock:skpwright-wasm \
    bindings/python/Cargo.lock:skpwright bindings/python/Cargo.lock:skpwright-python; do
    fixture
    edit "${pair%%:*}" "/^name = \"${pair##*:}\"\$/{
n
s/\"$V\"/\"0.0.0\"/
}"
    check fail "lock entry of ${pair##*:} in ${pair%%:*}"
done

fixture
mkdir -p "$STAGE/fx/bindings/wasm/pkg"
printf '{\n  "name": "skpwright",\n  "version": "%s",\n}\n' "$V" \
    >"$STAGE/fx/bindings/wasm/pkg/package.json"
check pass "built npm manifest that agrees" "v$V"
edit bindings/wasm/pkg/package.json "s/$V/$BAD/"
check fail "built npm manifest of another version" "v$V"

fixture
for file in $FILES CHANGELOG.md; do
    awk '{ printf "%s\r\n", $0 }' "$STAGE/fx/$file" >"$STAGE/edited"
    cp "$STAGE/edited" "$STAGE/fx/$file"
done
check pass "CRLF line endings" "v$V"

echo "$passed passed, $failed failed"
[ "$failed" -eq 0 ]
