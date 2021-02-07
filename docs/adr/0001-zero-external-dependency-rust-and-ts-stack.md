# ADR-0001: Zero External Dependencies in Core Rust and Browser TypeScript

## Status
Accepted

## Context
Hamilton Grid simulates, certifies, compresses, cryptographically hashes, and renders up to 1,000,000-cell grids at multi-million ticks per second while running reproducibly in air-gapped or restricted CI environments without external crate or npm package fetch fragility.

## Decision
All 8 Rust workspace crates (`hg-core`, `hg-cycle`, `hg-replay`, `hg-arena`, `hg-analysis`, `hg-verify`, `hg-web-bridge`, `hg-cli`) depend strictly on `std`. All cryptographic primitives (FIPS 180-4 SHA-256, Castagnoli CRC32C, Base64), lossless LZ77-style delta compression (`HGLZ01`), HTTP/1.1 + RFC 6455 WebSocket serving, TAR archiving, pure-Rust PNG export, and JSON parsing/serialization are implemented directly. The browser client uses native ES modules compiled via `tsc` with zero runtime npm packages (`WebGL2`, `Canvas2D`, `Web Workers`, `WebAudio`, `WebSocket`).

## Consequences
- `cargo build` and `cargo test` execute deterministically offline with zero supply-chain surface.
- Every binary codec (`HGCKPT01`, `HGDELT01`, `HGSTRM01`, `HGTILE01`, `HGBITP01`, `HGRLE01`) stays tiny, audit-friendly, and bit-exact across Rust and TypeScript.
- Slightly more internal utility code (e.g., HTTP/WS parsing, JSON parser, SHA-256) is owned directly inside `crates/hg-replay` and `crates/hg-cli`.
