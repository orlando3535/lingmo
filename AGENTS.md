# LingMo — agent instructions

This repository is LingMo, an AI-native product modeling engine written in Rust. The language is Ling 2; the geometry layer is a `Kernel` trait with OCCT B-rep and Manifold mesh-CSG implementations.

## Read first

- `README.md` — capabilities, quick start, current limits.
- `docs/LANGUAGE.md` — Ling syntax and builtins.
- `docs/ENGINE.md` — compiler, IR, bytecode VM, caching, kernels.
- `docs/ARCHITECTURE.md` — component map and data flow.
- `docs/PROTOCOL.md` — HTTP and MCP contracts.

## Commands

```powershell
# Windows MSYS2 UCRT64
$env:PATH = "C:\msys64\ucrt64\bin;$env:PATH"
cargo fmt --check
cargo test --all-targets
cargo test --all-targets --no-default-features
cargo build --release
```

- Default features use OCCT and the vendored HLR sources. First build downloads the prebuilt OCCT and compiles HLR; `.cargo/config.toml` uses `jobs = 1` to avoid OCCT link OOM.
- `--no-default-features` tests the Manifold-only build. `tests/occt.rs` is gated with `#![cfg(feature = "occt")]`.
- The executable is `target/release/lingmo.exe` on Windows, `target/release/lingmo` on Unix.

## Engineering rules

- **Keep the kernel boundary.** Geometry calls go through `src/kernel.rs`. `src/occt.rs` and the Manifold implementation in `kernel.rs` are the only modules that should know their backend.
- **Do not disguise approximations as exact.** OCCT results must come from real B-rep/HLR operations. If an operation is still implemented by Manifold or a tessellated hull, say so in docs and tests. Unsupported operations return `KERNEL_UNSUPPORTED`.
- **Preserve execution semantics.** `if` is lazy, `assert` is ordered, nodes are content-addressed, and `NodeCache` is shared across HTTP/MCP. Run `cargo test --test bytecode` after VM changes.
- **Increment checklist.** For each feature: metadata (if builtin), compiler type/dimension checks, evaluator/VM support, at least one positive and one error test, docs, `CHANGELOG.md`, and a commit. Bump the version and cache namespace together when releasing.
- **Vendored code.** Changes under `vendor/cadrum` must be minimal and documented. The OCCT HLR toolkit is vendored from OCCT 8.0.2 because the prebuilt package omits `TKHLR`.
- **Compatibility.** Keep CLI, HTTP, MCP and the installed `product-360-reconstruct` skill working. Run `scripts/http-smoke.mjs` and `scripts/mcp-smoke.mjs` when touching the server, protocols or model build.
- **No secrets.** Never commit tokens, local paths, generated `out/`, `target/`, or `dist/`.

## File map

- `src/parser.rs`, `src/compiler.rs`, `src/ir.rs`, `src/dimension.rs` — Ling front end.
- `src/bytecode.rs`, `src/evaluator.rs` — execution and node cache.
- `src/builtins.rs` — language primitives; delegates geometry to `Kernel`.
- `src/kernel.rs` — Kernel ABI and Manifold backend.
- `src/occt.rs` — OCCT B-rep/HLR/mechanical-feature backend.
- `src/model.rs` — `Engine`, metrics, hashes, errors.
- `src/render.rs`, `src/export.rs`, `src/drawing.rs` — PNG rendering, STL/OBJ export and HLR three-view + mid-Z section SVG engineering drawings.
- `src/server.rs`, `src/mcp.rs` — programmatic interfaces.
- `lib/std.ling` — standard components; `lib/mech.ling` — mechanical parts (flange, shaft, bushing, spacer, washer, hex-nut, keyed-shaft) with `:tol` metadata.
- `vendor/cadrum` — patched OCCT bindings.
- `docs/`, `examples/`, `skills/` — documentation, examples and the reconstruction skill.
