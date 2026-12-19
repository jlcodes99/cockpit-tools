# Tao Windows patches

Base: crates.io `tao 0.34.8`, checksum `9103edf55f2da3c82aea4c7fab7c4241032bfeea0e71fa557d98e00e7ce7cc20`.

## Input deadlock

Backport of https://github.com/tauri-apps/tao/pull/1215 (merged as `c704261c519c58cfdd0bc2d58ba24e06a0b71c92`) in `src/platform_impl/windows/{event_loop,keyboard,keyboard_layout,minimal_ime}.rs`.

The patch moves `PeekMessageW` calls outside input locks to prevent synchronous window-procedure reentry from deadlocking keyboard and IME handling. Non-Windows behavior is unchanged.

## Messages after event loop shutdown

Local fix for the `cannot move state from Destroyed` panic tracked in [tao#1180](https://github.com/tauri-apps/tao/issues/1180). On Windows, `WM_ENDSESSION` can end the loop before the thread stops receiving messages. The Windows event loop and runner ignore late events until `reset_runner` starts a new run. The normal shutdown callbacks still run once.

Run the regression tests on Windows with `cargo test --manifest-path vendor/tao/Cargo.toml --lib event_loop::runner::tests`.

Keep the upstream Apache-2.0 license. Remove this vendored override when the supported Tauri dependency range includes a released Tao version covering both fixes. Do not edit the Cargo registry cache.
