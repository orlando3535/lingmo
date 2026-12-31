# Changelog

## 0.3.0 — Length/Angle dimensions + Kernel ABI

### Language / static analysis
- Numeric literals preserve their explicit unit (Length/Angle) into the compiler; unitless numbers/parameters are inferred from context.
- Dimension algebra: exponents of Length (L) and Angle (A), addition/subtraction/comparisons require equal dimensions, multiplication/division add/subtract exponents.
- Geometry constraints enforce lengths, angles and dimensionless arguments for primitives, transforms, arrays, fillets, extrusions, trigonometry and math.
- Vector element dimensions are inferred/unified; `rotate [90 0 0]`, `move [x y z]`, `pattern :step` and `scale` are checked.
- New compile-time error `UNIT_MISMATCH` with source location and hint; `lingmo ir` now prints each node's resolved dimension and numeric unit.
- Tests expanded to 26 (including a valid/invalid dimension matrix and kernel operation smoke tests).

### Geometry engine
- New `src/kernel.rs`: object-safe `Kernel` trait, opaque `SolidShape`/`SectionShape` handles, structured `KernelError`, high-level feature methods.
- `ManifoldKernel` is the first backend; it owns all Manifold/CrossSection calls, including fillet/chamfer/shell/offset, booleans, hull, mesh, metrics.
- `builtins.rs` and `model.rs` no longer depend on `manifold3d`; `Engine::new()` uses Manifold and `Engine::with_kernel()` accepts another backend.
- Node-cache namespace includes kernel name/version; result `kernel` reflects the active backend.
- `supports_step()` hook reserved for future B-rep kernels; B-rep/STEP backend itself is not implemented yet.

### Tooling
- Version 0.3.0; model `id` prefix updated to `lingmo-v0.3`.
- Documentation updated: `docs/ENGINE.md`, `docs/LANGUAGE.md`, `docs/ARCHITECTURE.md`, `README.md`.

## 0.2.0 — Ling 2 compiler + incremental feature graph

### Language / compiler
- Ling is now compiled to a **lazy, content-addressed feature graph IR** (`src/ir.rs`).
- Compile-time symbol resolution and component argument validation.
- Components are inlined into the graph; recursive components are rejected with `RECURSION_UNSUPPORTED`.
- `use` now requires a string-literal path (library loading is a compile-time step).
- `if` is lazy (`Select` node); `assert` is an ordered effect (`Seq` + `Assert` nodes).
- Dead (non-final) expressions are no longer evaluated; only the final value and assertions reachable from it execute.
- Runtime values are now `Send + Sync`; geometry uses `Arc`.

### Engine
- Content-addressed node cache shared by HTTP, MCP and explicit `Engine` sessions.
- Parameter changes reuse unaffected geometry subgraphs; result timing reports `cacheHits`, `cacheMisses`, `evaluatedNodes`.
- New `lingmo ir` command to inspect the compiled feature graph.
- New `Engine` API; `build_model` remains as a compatibility wrapper using a process-global engine.

### Tooling
- CI workflow (format + tests).
- `.github/workflows/ci.yml`, `rustfmt.toml`, `docs/ENGINE.md`.
- `lingmo ir`, new timing fields in HTTP/MCP results.
- Removed the Web viewer/demo UI from the engine: the engine is headless (library + CLI + MCP + optional API-only HTTP).
- Compile-time geometry kind inference/checking (Solid/Section/Number/Vector/...); definite type errors are now phase `compile`.

## 0.1.0 — initial Rust engine + photo/video 360 skill

- Rust port of the Ling modeling engine with Manifold.
- CLI, HTTP API, Web viewer, MCP server.
- PNG software renderer, 360° turntable, transparent and custom-angle views.
- STL/OBJ export.
- `product-360-reconstruct` skill with self-contained Windows engine and helper scripts.
