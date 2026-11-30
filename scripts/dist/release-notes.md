<!--
Template of a release's body, read by release-notes.sh for release.yml. This
comment is left out of the body. The variables are listed in
release-notes.sh.

For whoever reviews the draft, before publishing it:
- Add a summary of what changed under "Changes", from CHANGELOG.md.
- The macOS line says the binaries are signed and notarized. No variable
  tells the template whether they were: if the release run printed the
  notice that they were signed ad hoc, say that instead.
- Add an install command for each package channel whose first version is
  out. The template lists only what every release has.
-->
Skpwright reads SketchUp `.skp` files and writes them for any release
from 3 to 8 and 2013 to 2027.

## Changes

See the [changelog](https://github.com/@REPOSITORY@/blob/@TAG@/CHANGELOG.md).

## Command-line tool

| Platform | Download |
|---|---|
| Linux x86_64 | [skpwright-x86_64-unknown-linux-musl-v@VERSION@.tar.gz](@DOWNLOAD_URL@skpwright-x86_64-unknown-linux-musl-v@VERSION@.tar.gz) |
| Linux arm64 | [skpwright-aarch64-unknown-linux-musl-v@VERSION@.tar.gz](@DOWNLOAD_URL@skpwright-aarch64-unknown-linux-musl-v@VERSION@.tar.gz) |
| Debian, Ubuntu | [skpwright_@VERSION@_amd64.deb](@DOWNLOAD_URL@skpwright_@VERSION@_amd64.deb), [skpwright_@VERSION@_arm64.deb](@DOWNLOAD_URL@skpwright_@VERSION@_arm64.deb) |
| Fedora, RHEL | [skpwright-@VERSION@-1.x86_64.rpm](@DOWNLOAD_URL@skpwright-@VERSION@-1.x86_64.rpm), [skpwright-@VERSION@-1.aarch64.rpm](@DOWNLOAD_URL@skpwright-@VERSION@-1.aarch64.rpm) |
| macOS, Apple silicon | [skpwright-aarch64-apple-darwin-v@VERSION@.tar.gz](@DOWNLOAD_URL@skpwright-aarch64-apple-darwin-v@VERSION@.tar.gz) |
| macOS, Intel | [skpwright-x86_64-apple-darwin-v@VERSION@.tar.gz](@DOWNLOAD_URL@skpwright-x86_64-apple-darwin-v@VERSION@.tar.gz) |
| Windows x86_64 | [skpwright-x86_64-pc-windows-msvc-v@VERSION@.zip](@DOWNLOAD_URL@skpwright-x86_64-pc-windows-msvc-v@VERSION@.zip) |
| Windows arm64 | [skpwright-aarch64-pc-windows-msvc-v@VERSION@.zip](@DOWNLOAD_URL@skpwright-aarch64-pc-windows-msvc-v@VERSION@.zip) |

Each archive holds the `skpwright` binary, the license and a README.
The Linux binaries are static and run on any distribution.

**Windows:** the Windows downloads are not signed. Windows SmartScreen
may show a warning the first time `skpwright.exe` runs; choose
"More info", then "Run anyway".

**macOS:** the binaries are signed with a Developer ID and notarized by
Apple. A bare binary cannot carry its notarization ticket, so the first
run checks it online.

With a Rust toolchain, `cargo install skpwright-cli --version @VERSION@`
builds this version from source.

## C library

`skpwright-c-<platform>-v@VERSION@.tar.gz` (`.zip` for Windows), in the
list of assets below, holds `include/skpwright.h`, the static and the
shared library under `lib/`, and `skpwright.pc` for pkg-config. The
Linux libraries are built for glibc. The Windows libraries are not
signed.

## JavaScript and Python

[skpwright-@VERSION@.tgz](@DOWNLOAD_URL@skpwright-@VERSION@.tgz) is the
npm package: `npm install ./skpwright-@VERSION@.tgz`. The `.whl` files
are the Python wheels for Python 3.10 and later, and
[skpwright-@VERSION@.tar.gz](@DOWNLOAD_URL@skpwright-@VERSION@.tar.gz)
is the Python source distribution.

## Checksums

Every file has a `.sha256` beside it, holding the line `sha256sum`
prints. To check a download, put both files in one directory and run
`sha256sum -c <file>.sha256`.
