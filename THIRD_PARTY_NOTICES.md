# Third-Party Notices

LingMo itself is MIT-licensed. The default build links the following third-party
software:

- **Manifold** — Apache-2.0 — <https://github.com/elalish/manifold>
- **manifold3d** (Rust bindings) — Apache-2.0 — <https://crates.io/crates/manifold3d>
- **OpenCASCADE (OCCT) 8.0.2** — LGPL-2.1 with the OCCT exception —
  <https://dev.opencascade.org/>
  - License: `licenses/OCCT_LGPL_21.txt`
  - Exception: `licenses/OCCT_LGPL_EXCEPTION.txt`
  - The HLR toolkit sources and required TKGeomAlgo template includes are vendored
    under `vendor/cadrum/third_party/occt/src/ModelingAlgorithms` to enable `project` and HLR drawing export.
- **cadrum** (Rust OCCT bindings) — MIT — <https://github.com/lzpel/cadrum>
  - License: `licenses/cadrum-MIT.txt`
  - LingMo vendors a patched 0.9.3 under `vendor/cadrum` to expose
    `BRepBuilderAPI_GTransform`, `BRepBndLib::AddOptimal`, face offset (including
    bevel/square 2D joins), face-based extrude/revolve, HLR projection and raw
    visible/hidden HLR path helpers; the vendored crate retains its MIT license
    in `vendor/cadrum/LICENSE`.
- **Three.js 0.160.0** — MIT — <https://threejs.org/>
  - License: `web/vendor/LICENSE-three.txt`
  - Vendored under `web/vendor/` and embedded into the `lingmo serve` workbench for the local 3D viewport.
- **ureq** (HTTP client for the OpenAI-compatible AI proxy) — MIT/Apache-2.0 — <https://crates.io/crates/ureq>
- Rust crates listed in `Cargo.lock` retain their own licenses.

The `occt` Cargo feature is enabled by default. Builds can exclude it with
`cargo build --release --no-default-features`, in which case the OCCT/cadrum
components are not linked.
