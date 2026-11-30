#!/usr/bin/env bash
# Sign macOS binaries and have Apple notarize them, before they are packed.
#
#   scripts/dist/sign-macos.sh <binary or dylib>...
#
# With APPLE_CERTIFICATE (a base64 .p12), APPLE_CERTIFICATE_PASSWORD and
# APPLE_SIGNING_IDENTITY: signed with the Developer ID, the hardened runtime
# and a timestamp. With APPLE_API_ISSUER, APPLE_API_KEY (the key id) and
# APPLE_API_KEY_CONTENT (the .p8 text) as well, a zip of the files is sent to
# the notary service and must be accepted. Nothing is stapled: a bare binary
# cannot carry its ticket. APPLE_TEAM_ID is part of the shared set of secrets;
# an API key needs no team id.
#
# With none of a group set, the files are signed ad hoc (first group) or are
# not notarized (second), with a notice. A group set in part is an error.
# A static library is not signed.

source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

[ $# -ge 1 ] || die "usage: sign-macos.sh <file>..."
[ "$(uname -s)" = Darwin ] || die "signing needs macOS"
for file in "$@"; do
    [ -f "$file" ] || die "no $file"
    case "$file" in *.a) die "a static library is not signed: $file" ;; esac
done

# How many of the named variables hold something.
count_set() {
    local name n=0
    for name in "$@"; do
        if [ -n "${!name:-}" ]; then n=$((n + 1)); fi
    done
    echo "$n"
}
certificate="$(count_set APPLE_CERTIFICATE APPLE_CERTIFICATE_PASSWORD APPLE_SIGNING_IDENTITY)"
api="$(count_set APPLE_API_ISSUER APPLE_API_KEY APPLE_API_KEY_CONTENT)"

if [ "$certificate" -eq 0 ]; then
    [ "$api" -eq 0 ] || notice "an API key is set but no certificate; nothing is notarized"
    for file in "$@"; do
        codesign --force --sign - "$file"
        codesign --verify --strict "$file"
    done
    notice "no signing certificate: signed ad hoc, not notarized"
    exit 0
fi
[ "$certificate" -eq 3 ] ||
    die "set all of APPLE_CERTIFICATE, APPLE_CERTIFICATE_PASSWORD and APPLE_SIGNING_IDENTITY, or none"
[ "$api" -eq 0 ] || [ "$api" -eq 3 ] ||
    die "set all of APPLE_API_ISSUER, APPLE_API_KEY and APPLE_API_KEY_CONTENT, or none"

umask 077
work="$(mktemp -d "${TMPDIR:-/tmp}/skpwright-sign.XXXXXX")"
keychain="$work/signing.keychain-db"
previous=()
while IFS= read -r line; do
    line="${line#*\"}"
    previous[${#previous[@]}]="${line%\"*}"
done < <(security list-keychains -d user)

cleanup() {
    if [ "${#previous[@]}" -gt 0 ]; then
        security list-keychains -d user -s "${previous[@]}" || true
    fi
    security delete-keychain "$keychain" >/dev/null 2>&1 || true
    rm -rf "$work"
}
trap cleanup EXIT

# A throwaway keychain that holds the certificate for this run alone.
password="$(openssl rand -hex 24)"
printf '%s' "$APPLE_CERTIFICATE" | base64 --decode >"$work/certificate.p12"
security create-keychain -p "$password" "$keychain"
security set-keychain-settings -lut 21600 "$keychain"
security unlock-keychain -p "$password" "$keychain"
security import "$work/certificate.p12" -k "$keychain" -f pkcs12 \
    -P "$APPLE_CERTIFICATE_PASSWORD" -T /usr/bin/codesign
security set-key-partition-list -S apple-tool:,apple:,codesign: \
    -s -k "$password" "$keychain" >/dev/null
security list-keychains -d user -s "$keychain" ${previous[@]+"${previous[@]}"}

for file in "$@"; do
    codesign --force --options runtime --timestamp \
        --keychain "$keychain" --sign "$APPLE_SIGNING_IDENTITY" "$file"
    codesign --verify --strict --verbose=2 "$file"
done
notice "signed with the Developer ID"

if [ "$api" -eq 0 ]; then
    notice "no App Store Connect API key: not notarized"
    exit 0
fi

mkdir "$work/submission"
for file in "$@"; do
    name="$(basename "$file")"
    [ ! -e "$work/submission/$name" ] || die "two files are named $name"
    cp "$file" "$work/submission/$name"
done
ditto -c -k "$work/submission" "$work/submission.zip"
printf '%s\n' "$APPLE_API_KEY_CONTENT" >"$work/key.p8"
auth=(--key "$work/key.p8" --key-id "$APPLE_API_KEY" --issuer "$APPLE_API_ISSUER")

# The exit status alone does not say that the submission was accepted.
status=0
xcrun notarytool submit "$work/submission.zip" "${auth[@]}" \
    --wait --timeout 45m --output-format json >"$work/result.json" || status=$?
cat "$work/result.json"
echo
if [ "$status" -ne 0 ] || ! grep -Eq '"status" *: *"Accepted"' "$work/result.json"; then
    id="$(sed -n 's/.*"id" *: *"\([^"]*\)".*/\1/p' "$work/result.json" | head -n 1)"
    if [ -n "$id" ]; then
        xcrun notarytool log "$id" "${auth[@]}" || true
    fi
    die "notarization was not accepted"
fi
notice "notarized"
