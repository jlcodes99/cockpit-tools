# Dubias

Vendored from [Ikaleio/dubias](https://github.com/Ikaleio/dubias) at
`9db0f219503bbad738f98d26624992486e47108a` under the included MIT LICENSE.

The scoring, sequence checks and reranking follow `sdk/rust/src` unchanged.
Porting changes are Rust 2021 module paths and reuse of Cockpit's rand and
zstd. The integration exposes the template language and in-memory detector,
checks published metadata, and represents invalid rounds as unscorable.
Cockpit owns HTTP, storage, and cancellation outside this module.

To run the ignored reference tests set DUBIAS_REF to that checkout and
DUBIAS_DATA to a directory with its matching bundle.json and shared_detector.bin.
