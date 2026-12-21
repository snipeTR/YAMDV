# ADR-0005: Dependency `serde_json` (=1.0.157), xtask only

- Status: accepted (Phase 001); pin moved to =1.0.157 in 2.1.5 (RUSTSEC-2026-0659, RUSTSEC-2026-0649, RUSTSEC-2026-0650; serde/serde_core 1.0.229 was yanked, now 1.0.230)

Context: memprobe writes machine-readable results (schema `yamdv.memprobe/1`) for CI artifacts and later budget gates.

Decision: use `serde_json` with `std`, through the untyped `Value`/`json!` API, which needs no derive macros. It is a dev tool and never linked into the product. Licence: MIT OR Apache-2.0.

Alternatives: hand-rolled JSON writer (escaping bugs); `miniserde`.

Consequences: none on the product.
