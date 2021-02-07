# ADR-0007: Lowercase 16-Hex Digest Encoding Instead of JSON Numbers

## Status
Accepted

## Context
During initial verifier integration, encoding 64-bit state digests (`u64`) as bare JSON numeric literals caused precision loss because JSON parsers backed by IEEE-754 `f64` round bits below $2^{11}$ above $2^{53}$.

## Decision
All 64-bit state, cycle, chain, and trajectory digests serialized to JSON (`end_digest_hex`, `final_digest_hex`, `digest_hex`, `hash_chain_tail_hex`, golden vectors) MUST use fixed-width 16-character lowercase hexadecimal strings (`{:016x}`). Full artifact manifests use 64-character lowercase SHA-256 hex digests. Both Rust (`hg-replay`) and TypeScript (`canonical_hash_web.ts`) follow this encoding.

## Consequences
- Zero bit truncation across Rust `u64`, TypeScript `BigInt`, and browser JSON payloads.
- Semantic negative control #2 (single-bit digest corruption) triggers deterministic rejection on any single hex nibble flip.
