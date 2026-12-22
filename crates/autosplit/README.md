# patina-autosplit

Runs LiveSplit auto-splitters (WebAssembly modules) for Patina's speedrun timer.

This crate is a fork of `livesplit-auto-splitting` from [livesplit-core](https://github.com/LiveSplit/livesplit-core) at commit `77f3a1d668c2a96a914a5bf392dd4de60df2853f`, by Christopher Serr and the LiveSplit contributors. It keeps the upstream licence, MIT OR Apache-2.0 (`LICENSE-MIT`, `LICENSE-APACHE`), and the upstream auto-splitter API, so auto-splitters built for LiveSplit run unchanged.

What the fork changes, and why (docs/decisions.md, 2026-12-22):

- No file system. Upstream mounts the host's whole file system read-only at `/mnt` (every drive on Windows) and sets `SCRIPT_PATH`. Here WASI has no preopened folder, no environment variable, no argument and no network.
- Processes go through the host. `Timer::may_attach` is asked about every process an auto-splitter tries to attach to or list. A refused process looks like a missing one. Upstream lets an auto-splitter read the memory of any process the user can.
- Memory is capped at 256 MiB, with one instance per store.
- Built against Patina's pinned wasmtime instead of upstream's.

The upstream auto-splitter API documentation is kept in `src/lib.rs`.
