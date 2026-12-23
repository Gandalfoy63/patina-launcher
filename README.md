<div align="center">

<img src="https://raw.githubusercontent.com/Gandalfoy63/patina/main/brand/intro/full.gif" alt="Patina launcher" width="360">

### Every game you own, in one library.

[![Windows, Linux, Steam Deck](https://img.shields.io/badge/runs%20on-Windows%20%7C%20Linux%20%7C%20Steam%20Deck-63bdf5?style=flat-square&labelColor=16202c)](https://github.com/Gandalfoy63/patina-launcher) [![CI](https://img.shields.io/github/actions/workflow/status/Gandalfoy63/patina-launcher/ci.yml?branch=main&label=checks&style=flat-square&labelColor=16202c)](https://github.com/Gandalfoy63/patina-launcher/actions) [![Licence: GPL-3.0](https://img.shields.io/badge/licence-GPL--3.0-63bdf5?style=flat-square&labelColor=16202c)](LICENSE)

[Patina home](https://github.com/Gandalfoy63/patina) &nbsp;|&nbsp; [Launcher](https://github.com/Gandalfoy63/patina-launcher) &nbsp;|&nbsp; [Depot](https://github.com/Gandalfoy63/patina-depot) &nbsp;|&nbsp; [Companion](https://github.com/Gandalfoy63/patina-companion)

</div>

<p align="center">
  <img src="https://raw.githubusercontent.com/Gandalfoy63/patina/main/docs/images/home.webp" alt="The launcher's Home page" width="800">
</p>

# Patina launcher

The desktop launcher of [Patina](https://github.com/Gandalfoy63/patina): PC store games and emulated console games in one library, for Windows, Linux and the Steam Deck.

The Windows installer includes usvfs from Mod Organizer 2 (GPL-3.0-or-later), unchanged, to show games their mods. Its source is at https://github.com/ModOrganizer2/usvfs (release v0.5.7.2).

## Build and run

Clone it with its shared code, the [patina](https://github.com/Gandalfoy63/patina) repository, which sits in `shared/`:

```sh
git clone --recurse-submodules https://github.com/Gandalfoy63/patina-launcher.git
cd patina-launcher
pnpm install
git config core.hooksPath .githooks   # gitleaks pre-commit hook
```

```sh
scripts/launch.sh                     # launcher in development mode (hot reload)
scripts/launch.sh --release           # optimized launcher, rebuilt when the sources changed
```

Requirements: Rust (the version in `rust-toolchain.toml` installs itself through rustup), Node.js 26, pnpm, and on Linux the Tauri system libraries (`webkit2gtk-4.1`, `libsoup3`, `librsvg`, `libayatana-appindicator`).

## Big Picture, the Linux session and the Steam Deck

Big Picture is Patina full screen for a TV or a handheld, driven by a controller. Open it from the TV button in the top bar, the controller's Home button, or `patina --big-picture`.

- **Linux session**: install gamescope, then Settings > Big Picture > **Install session**. The login screen then offers a Patina session; **Switch to desktop** in its power menu goes back to your desktop.
- **Steam Deck**: download the AppImage in Desktop Mode, make it executable, start it, then Settings > Big Picture > **Add to the app menu**. In Steam choose **Add a non-Steam game**, pick **Patina Big Picture**, and start it from Game Mode.

## Going back to an older version

Patina goes back by itself when an update does not start. To return to 0.1.5 by hand, put back the library from before the update too, because 0.1.5 cannot open the newer one:

1. Close Patina.
2. In `~/.local/share/app.patina.launcher/`, move `patina.db`, `patina.db-wal` and `patina.db-shm` (if they are there) to another folder.
3. Copy `update/patina-before-0.1.6-from-38.db` from there to `patina.db`, then start 0.1.5.

On Windows the library is in `%APPDATA%\app.patina.launcher` and the copy in `%LOCALAPPDATA%\app.patina.launcher\update`. Patina removes the copy at the second start that works.

## Releases

`scripts/release.sh 0.2.0` sets the version in the root `Cargo.toml`, runs every check below, builds the installer for this platform (AppImage on Linux, NSIS setup on Windows) into `release/v0.2.0/` with a `SHA256SUMS` file, then commits and tags `v0.2.0`. It never pushes. `git push origin main v0.2.0` starts the release workflow, which builds Linux and Windows and attaches both installers to a draft GitHub release; publishing the draft is a manual step.

`scripts/release.sh --build-only` checks and builds the current version without committing or tagging.

A tag with a suffix (`v0.3.0-beta.1`) is a beta. Publishing a draft moves the update channels to it: the beta channel gets every release, the stable channel only releases without a suffix.

### Windows signing (SignPath Foundation)

Once SignPath Foundation approves the project, add the GitHub.com trusted build system to the SignPath project, paste `packaging/signpath/artifact-configuration.xml` as its artifact configuration, and set the repository variables `SIGNPATH_ORGANIZATION_ID`, `SIGNPATH_PROJECT_SLUG` and `SIGNPATH_SIGNING_POLICY_SLUG` and the secret `SIGNPATH_API_TOKEN`. The release workflow then has the draft's installer signed, signs it again for the updater and replaces it before you publish. Without them the job is skipped and the installer stays unsigned. The program inside the installer is not signed on its own.

### AUR package

Linux releases also carry a deb, which the AUR package `patina-bin` repackages (`packaging/aur/PKGBUILD.in`, rendered by `scripts/aur-package.sh`). Publishing a stable release renders the package from the release's deb and pushes it to the AUR when the repository secret `AUR_SSH_PRIVATE_KEY` (the SSH key of the AUR account that maintains `patina-bin`) and the variable `AUR_MAINTAINER` are set. Create the `patina-bin` package on the AUR once with that account. A package install never updates itself: pacman does.

### Updater key (once)

Launchers only install updates signed with the project's key. Make it on your own machine, never in the repository:

```sh
pnpm tauri signer generate -w ~/.tauri/patina-updater.key
```

Store the private key file's content as the repository secret `TAURI_SIGNING_PRIVATE_KEY` (and its password as `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`), and the public key it prints as the repository variable `PATINA_UPDATER_PUBKEY`. A build made without them works but cannot update itself. Losing the private key means users must install the next version by hand.

## Changing shared code

Edit and commit inside `shared/` (a normal checkout of `patina`), push it, then commit the new `shared` revision here. `git submodule update --init` brings a checkout back to the revision this repository expects.

## Checks

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo deny check
pnpm lint
```

## Licence

GPL-3.0-only, see [LICENSE](LICENSE).
