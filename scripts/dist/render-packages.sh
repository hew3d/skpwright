#!/usr/bin/env bash
# Render the Homebrew formula, the Scoop manifest and the winget manifests of
# the release whose assets are in one directory. Each asset's .sha256 file
# gives its digest; the asset itself is hashed too, so a stale or wrong
# .sha256 fails here.
#
#   scripts/dist/render-packages.sh <assets-directory> [<output-directory>]
#
# Writes, under the output directory (default target/dist-packages/; not
# under target/dist-out/, whose files are the release's assets):
#   Formula/skpwright.rb                          the Homebrew formula
#   bucket/skpwright.json                         the Scoop manifest
#   manifests/h/Hew3D/Skpwright/<version>/*.yaml  winget, for a first hand
#                                                 submission; later versions
#                                                 come from winget-releaser
# publish.yml copies the first two into the tap and the bucket
# (publish-repo.sh).

source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

[ $# -ge 1 ] && [ $# -le 2 ] || die "usage: render-packages.sh <assets-directory> [<output-directory>]"
assets="$1"
out="${2:-$ROOT/target/dist-packages}"
[ -d "$assets" ] || die "no directory $assets"

V="$(workspace_version)"
TAG="v$V"
REPO="$(toml_value "$ROOT/Cargo.toml" workspace.package repository)"
case "$REPO" in https://github.com/*/*) ;; *) die "Cargo.toml's repository is not a GitHub URL: \"$REPO\"" ;; esac
DESC="Reads, converts and writes SketchUp .skp files"
LICENSE_ID="GPL-3.0-only"

# The digest of one asset: its .sha256 must name it and hold the digest of
# the file.
asset_sha() {
    local name="$1" file line hex
    file="$assets/$name"
    [ -f "$file" ] || die "no $name in $assets"
    [ -f "$file.sha256" ] || die "no $name.sha256 in $assets"
    line="$(tr -d '\r' <"$file.sha256")"
    hex="${line%% *}"
    [ "$line" = "$hex  $name" ] || die "$name.sha256 does not hold the line for $name"
    [ "$(sha256_hex "$file")" = "$hex" ] || die "$name does not match its .sha256"
    echo "$hex"
}

# The address of one asset of this release.
asset_url() {
    echo "$REPO/releases/download/$TAG/$1"
}

mac_arm="skpwright-aarch64-apple-darwin-$TAG.tar.gz"
mac_intel="skpwright-x86_64-apple-darwin-$TAG.tar.gz"
linux_arm="skpwright-aarch64-unknown-linux-musl-$TAG.tar.gz"
linux_intel="skpwright-x86_64-unknown-linux-musl-$TAG.tar.gz"
win_x64="skpwright-x86_64-pc-windows-msvc-$TAG.zip"
win_arm="skpwright-aarch64-pc-windows-msvc-$TAG.zip"

sha_mac_arm="$(asset_sha "$mac_arm")"
sha_mac_intel="$(asset_sha "$mac_intel")"
sha_linux_arm="$(asset_sha "$linux_arm")"
sha_linux_intel="$(asset_sha "$linux_intel")"
sha_win_x64="$(asset_sha "$win_x64")"
sha_win_arm="$(asset_sha "$win_arm")"
sha_win_x64_upper="$(tr 'a-f' 'A-F' <<<"$sha_win_x64")"
sha_win_arm_upper="$(tr 'a-f' 'A-F' <<<"$sha_win_arm")"

rm -rf "$out"
mkdir -p "$out/Formula" "$out/bucket"

# Homebrew formula. The macOS and Linux archives each hold the binary at
# their top level; the Linux binary is static (musl).
cat >"$out/Formula/skpwright.rb" <<FORMULA
# Rendered by scripts/dist/render-packages.sh from the assets of $TAG.
# Do not edit by hand: the next release replaces it.
class Skpwright < Formula
  desc "$DESC"
  homepage "$REPO"
  version "$V"
  license "$LICENSE_ID"

  on_macos do
    on_arm do
      url "$(asset_url "$mac_arm")"
      sha256 "$sha_mac_arm"
    end
    on_intel do
      url "$(asset_url "$mac_intel")"
      sha256 "$sha_mac_intel"
    end
  end

  on_linux do
    on_arm do
      url "$(asset_url "$linux_arm")"
      sha256 "$sha_linux_arm"
    end
    on_intel do
      url "$(asset_url "$linux_intel")"
      sha256 "$sha_linux_intel"
    end
  end

  def install
    bin.install "skpwright"
    doc.install "README.md", "LICENSE"
  end

  test do
    assert_match "skpwright #{version}", shell_output("#{bin}/skpwright --version")
  end
end
FORMULA

# Scoop manifest. \$version and \$url are Scoop's own placeholders, so they
# are escaped for the shell.
cat >"$out/bucket/skpwright.json" <<MANIFEST
{
    "version": "$V",
    "description": "$DESC",
    "homepage": "$REPO",
    "license": "$LICENSE_ID",
    "architecture": {
        "64bit": {
            "url": "$(asset_url "$win_x64")",
            "hash": "$sha_win_x64"
        },
        "arm64": {
            "url": "$(asset_url "$win_arm")",
            "hash": "$sha_win_arm"
        }
    },
    "bin": "skpwright.exe",
    "checkver": "github",
    "autoupdate": {
        "architecture": {
            "64bit": {
                "url": "$REPO/releases/download/v\$version/skpwright-x86_64-pc-windows-msvc-v\$version.zip"
            },
            "arm64": {
                "url": "$REPO/releases/download/v\$version/skpwright-aarch64-pc-windows-msvc-v\$version.zip"
            }
        },
        "hash": {
            "url": "\$url.sha256"
        }
    }
}
MANIFEST

# winget: a portable zip with the binary inside, for a first hand submission.
# Hashes are upper case, as winget-releaser writes them.
W="$out/manifests/h/Hew3D/Skpwright/$V"
mkdir -p "$W"
cat >"$W/Hew3D.Skpwright.yaml" <<VERSION
# yaml-language-server: \$schema=https://aka.ms/winget-manifest.version.1.6.0.schema.json

PackageIdentifier: Hew3D.Skpwright
PackageVersion: $V
DefaultLocale: en-US
ManifestType: version
ManifestVersion: 1.6.0
VERSION

cat >"$W/Hew3D.Skpwright.installer.yaml" <<INSTALLER
# yaml-language-server: \$schema=https://aka.ms/winget-manifest.installer.1.6.0.schema.json

PackageIdentifier: Hew3D.Skpwright
PackageVersion: $V
MinimumOSVersion: 10.0.0.0
Installers:
  - Architecture: x64
    InstallerType: zip
    NestedInstallerType: portable
    NestedInstallerFiles:
      - RelativeFilePath: skpwright.exe
        PortableCommandAlias: skpwright
    InstallerUrl: $(asset_url "$win_x64")
    InstallerSha256: $sha_win_x64_upper
  - Architecture: arm64
    InstallerType: zip
    NestedInstallerType: portable
    NestedInstallerFiles:
      - RelativeFilePath: skpwright.exe
        PortableCommandAlias: skpwright
    InstallerUrl: $(asset_url "$win_arm")
    InstallerSha256: $sha_win_arm_upper
ManifestType: installer
ManifestVersion: 1.6.0
INSTALLER

cat >"$W/Hew3D.Skpwright.locale.en-US.yaml" <<LOCALE
# yaml-language-server: \$schema=https://aka.ms/winget-manifest.defaultLocale.1.6.0.schema.json

PackageIdentifier: Hew3D.Skpwright
PackageVersion: $V
PackageLocale: en-US
Publisher: Hew3D
PublisherUrl: https://hew3d.com/
PackageName: Skpwright
PackageUrl: $REPO
License: $LICENSE_ID
LicenseUrl: $REPO/blob/$TAG/LICENSE
ShortDescription: $DESC
ManifestType: defaultLocale
ManifestVersion: 1.6.0
LOCALE

echo "rendered $TAG packages in $out"
