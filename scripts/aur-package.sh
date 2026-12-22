#!/usr/bin/env bash
# Renders the AUR package (PKGBUILD and .SRCINFO) for a released version.
#
#   scripts/aur-package.sh <version> <deb file> <repository url> <maintainer> <out dir>
#
# The deb is the one attached to the GitHub release: its SHA-256 goes in the
# PKGBUILD. .SRCINFO is written here because the release runner has no makepkg.
set -euo pipefail

fail() {
  echo "aur-package: $*" >&2
  exit 1
}

[[ $# -eq 5 ]] || fail "usage: $0 <version> <deb file> <repository url> <maintainer> <out dir>"
version=$1 deb=$2 url=${3%/} maintainer=$4 out=$5

[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || fail "the AUR package follows stable versions only, not '$version'"
[[ -f $deb ]] || fail "no deb at $deb"
[[ $url =~ ^https://[A-Za-z0-9./_-]+$ ]] || fail "the repository URL must be https"
[[ $maintainer != *$'\n'* && -n $maintainer ]] || fail "the maintainer must be one line"

root=$(cd "$(dirname "$0")/.." && pwd)
sha256=$(sha256sum -- "$deb" | cut -d' ' -f1)
mkdir -p "$out"

sed -e "s|@VERSION@|$version|g" -e "s|@SHA256@|$sha256|g" -e "s|@URL@|$url|g" \
  -e "s|@MAINTAINER@|${maintainer//|/\\|}|g" \
  "$root/packaging/aur/PKGBUILD.in" >"$out/PKGBUILD"

# The fields makepkg --printsrcinfo would print for this PKGBUILD.
{
  printf 'pkgbase = patina-bin\n'
  printf '\tpkgdesc = %s\n' "Game launcher that brings PC store games and emulated console games into one library"
  printf '\tpkgver = %s\n\tpkgrel = 1\n' "$version"
  printf '\turl = %s\n\tarch = x86_64\n\tlicense = GPL-3.0-only\n' "$url"
  for dependency in gtk3 hicolor-icon-theme libayatana-appindicator librsvg libsoup3 webkit2gtk-4.1; do
    printf '\tdepends = %s\n' "$dependency"
  done
  printf '\toptdepends = gamescope: the Patina session for Big Picture\n'
  printf '\toptdepends = gpu-screen-recorder: replay clips\n'
  printf '\toptdepends = wine: Windows games outside Steam\n'
  printf '\tprovides = patina\n\tconflicts = patina\n'
  printf '\tnoextract = Patina_%s_amd64.deb\n' "$version"
  printf '\tsource = Patina_%s_amd64.deb::%s/releases/download/v%s/Patina_%s_amd64.deb\n' \
    "$version" "$url" "$version" "$version"
  printf '\tsha256sums = %s\n' "$sha256"
  printf '\npkgname = patina-bin\n'
} >"$out/.SRCINFO"

echo "Rendered patina-bin $version in $out"
