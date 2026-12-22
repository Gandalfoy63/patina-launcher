#!/usr/bin/env bash
# Builds a Patina release for this platform.
#
#   scripts/release.sh <version>      bump to <version>, check, build, commit and tag v<version>
#   scripts/release.sh --build-only   check and build the current version; no commit, no tag
#
# Installers and SHA256SUMS land in release/v<version>/. Nothing is pushed:
# `git push origin main v<version>` starts the release workflow, which builds
# Linux and Windows and drafts the GitHub release.
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"

usage() {
  sed -n '2,9p' "$0" | sed 's/^# \{0,1\}//'
}

fail() {
  echo "release: $*" >&2
  exit 1
}

# The single source of the version: [workspace.package] in the root Cargo.toml.
current_version() {
  awk '/^\[workspace.package\]/ { inside = 1; next }
       /^\[/ { inside = 0 }
       inside && /^version = / { gsub(/"/, "", $3); print $3; exit }' Cargo.toml
}

set_version() {
  local next=$1
  awk -v next_version="$next" '/^\[workspace.package\]/ { inside = 1 }
       /^\[/ && !/^\[workspace.package\]/ { inside = 0 }
       inside && /^version = / && !done { print "version = \"" next_version "\""; done = 1; next }
       { print }' Cargo.toml >Cargo.toml.next
  mv Cargo.toml.next Cargo.toml
  # Refresh the workspace's own entries in Cargo.lock, nothing else.
  cargo update --workspace --quiet
}

run_checks() {
  echo "Running checks"
  cargo fmt --all --check
  cargo clippy --workspace --all-targets -- -D warnings
  cargo test --workspace --quiet
  cargo deny check --hide-inclusion-graph
  pnpm lint
}

build_installers() {
  local version=$1 out="release/v$1" bundles
  case "$(uname -s)" in
    Linux) bundles=appimage,deb ;;
    MINGW* | MSYS* | CYGWIN*) bundles=nsis ;;
    *) fail "Patina ships for Linux and Windows only" ;;
  esac
  echo "Building $bundles for v$version"
  pnpm tauri build --bundles "$bundles"

  rm -rf "$out"
  mkdir -p "$out"
  find target/release/bundle -type f \( -name "*_${version}_*.AppImage" -o -name "*_${version}_*.deb" -o -name "*_${version}_*-setup.exe" \) \
    -exec cp {} "$out/" \;
  [[ -n "$(ls -A "$out")" ]] || fail "no installer for v$version in target/release/bundle"
  (cd "$out" && sha256sum -- * >SHA256SUMS)
  echo "Built:"
  ls -l "$out"
}

[[ -d node_modules ]] || pnpm install --frozen-lockfile

case "${1:-}" in
  --build-only)
    run_checks
    build_installers "$(current_version)"
    ;;
  -h | --help | "")
    usage
    ;;
  *)
    version=$1
    [[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || fail "version must look like 1.2.3, not '$version'"
    [[ $(git branch --show-current) == main ]] || fail "release from main"
    [[ -z $(git status --porcelain) ]] || fail "commit or stash your changes first"
    ! git rev-parse -q --verify "refs/tags/v$version" >/dev/null || fail "tag v$version already exists"

    set_version "$version"
    # A failed check or build leaves the version where it was.
    trap 'git checkout --quiet -- Cargo.toml Cargo.lock; echo "release: version change undone" >&2' ERR
    run_checks
    build_installers "$version"
    trap - ERR
    git add Cargo.toml Cargo.lock
    git commit --quiet -m "chore(release): v$version"
    git tag -a "v$version" -m "Patina v$version"
    echo "Tagged v$version. Push it with: git push origin main v$version"
    ;;
esac
