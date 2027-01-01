<div align="center">

<img src="./docs/images/lingmo-logo.svg" width="112" height="112" alt="LingMo" />

# AI Modeling

**LingMo — an independent AI modeling engine built for domestic Chinese models**

Open-source, AI-agent-first, code-as-model: Ling 2 language/compiler · OCCT B-rep / Manifold dual kernels · MCP · local CG workbench · headless rendering · DeepSeek / Qwen / Zhipu GLM / Kimi ready.

> Give a domestic model a text brief, a reference image, a Ling program or a set of product photos. It builds the model in Ling, renders it, reads the metrics, and iterates. The model is versionable code, not a sequence of mouse clicks.

[![License](./docs/images/badges/license.svg)](./LICENSE)
[![CI](https://github.com/orlando3535/lingmo/actions/workflows/ci.yml/badge.svg)](https://github.com/orlando3535/lingmo/actions/workflows/ci.yml)
![Rust](./docs/images/badges/rust.svg)
![OCCT](./docs/images/badges/occt.svg)
![MCP](./docs/images/badges/mcp.svg)
[![Website](./docs/images/badges/website.svg)](https://orlando3535.github.io/lingmo/)

[中文](./README.md)

</div>

> **Current stage (v0.50.0)**: the Ling 2 compiler, feature-graph bytecode VM, ADT variants with `match`, top-level first-class function values with anonymous `lambda`, closures, direct recursion and block-level mutual recursion, OCCT/Manifold kernels, semantic topology-name selection, countersunk holes, simplified external thread rods, MCP/HTTP/CLI, headless rendering with key/fill/rim studio lighting, procedural environment presets (studio/soft/dark/none), PBR-style metallic/roughness/Fresnel material response, gradient/solid background control, per-part color and material via `paint`/`scene`, a soft cast shadow with a contact layer, STEP I/O, OBJ mesh-asset import via `import-obj`, GLB (glTF 2.0) mesh-asset import via `import-glb` with node transforms, optional `:split true` named parts and material `baseColorFactor` per-vertex colors, GLB export with normals/vertex colors, standard components with `:tol` metadata, a mechanical parts library (including hex nuts and keyed shafts), point/axis `mate` assembly alignment, SVG engineering drawings with visible/dashed hidden HLR lines plus an unhatched mid-Z SECTION A-A, native OCCT 2D bevel/square section offsets, the text/reference-image/photo/video modeling and commercial-rendering skill, and a **local CG workbench with a 3D viewport and DeepSeek/Qwen/GLM/Kimi-compatible AI assistant** are usable. LingMo is not a complete replacement for high-end CAD or Blender; see [Current limits](./README.md#limits).

## Why LingMo

Traditional CAD is designed around pointing, dragging, menus and constraint dialogs. AI is poor at that interface and gets no reliable structured feedback. LingMo makes the engine itself AI-native, with domestic-model workflows as a first-class target:

- **Built for domestic models**: DeepSeek, Qwen, Zhipu GLM and Kimi/Moonshot can drive the same independent engine through MCP or the workbench AI panel. The AI only writes Ling source; compilation, validation, modeling and rendering happen locally.

- **The language is the API.** An editable, versionable, diffable Ling source file replaces mouse gestures.
- **Errors are part of the product.** Every failure has a stable `code`, a message, an actionable hint, a source location and a snippet.
- **AI can see its result.** Builds return volume, surface area, bounding box, centre of mass, genus, triangle count and PNG views.
- **Parameters are first-class.** `ling_set` changes parameters without changing the feature graph.
- **A small, stable tool surface.** MCP exposes seven tools for modeling, tuning, rendering, export and documentation.

## Core capabilities

| Capability | What you get |
|---|---|
| **AI-native interfaces** | MCP, CLI, HTTP API and a local CG workbench; every build returns metrics, PNG views and structured errors |
| **CG workbench** | `lingmo serve` embeds a Bambu-style local UI: examples, Ling source editor, local OBJ/GLB upload, Three.js viewport, object tree with selection highlight, live selected-object transforms, live parameter panel, model/part inspector, render preview, 360° turntable, STL/OBJ/GLB export downloads, OpenAI-compatible domestic-model presets and `import-obj`/`import-glb` mesh assets combined with CAD parts in a scene |
| **Ling language** | S-expressions, parameterized components, `use` libraries, runtime-tagged ADTs (`datatype`/`match`), `defun`/`lambda`/`apply` first-class functions, closures and self/mutual recursion, `paint`/`scene` per-part colors, lazy `if`, `assert`, Length/Angle units and compile-time dimension checks |
| **Bytecode execution** | Feature-graph IR is lowered to per-node bytecode; shared nodes use content-addressed caching for incremental rebuilds |
| **OCCT B-rep kernel** | Exact primitives, booleans, fillet/chamfer, shell, native 2D sections, HLR projection, STEP I/O, hull and mechanical features |
| **Manifold fallback** | Mesh CSG, Minkowski fillet/chamfer/shell and section offsets without linking OCCT |
| **Mechanical features** | `hole` (blind/through/counterbore/countersink), simplified internal `thread`, simplified external `thread-rod`, standalone `loft`, polyline `sweep`, `pattern`/`ring`, and point/axis `mate` assembly alignment |
| **Visual feedback** | Rust software rasterizer with key/fill/rim studio lighting, procedural environment presets (studio/soft/dark/none), PBR-style metallic/roughness/Fresnel material presets (`product`/`plastic`, `matte`, `metal`, `chrome`, `rubber`, `glossy`), per-part color and material via `paint`/`scene`, gradient/solid background control and a soft cast/contact ground shadow, four-view `sheet`, 360° turntable and transparent renders; no browser or GPU required |
| **Engineering drawing** | Kernel HLR TOP/FRONT/RIGHT SVG plus an unhatched mid-Z SECTION A-A, with A4 border, title block, projected dimensions and a parameter-tolerance table; OCCT also emits dashed hidden lines, curves are discretized |
| **Modeling and rendering skill** | `product-360-reconstruct` turns text briefs, reference images, photos or videos into a Ling model, with scale checks, commercial render presets, reference views and a turntable |
| **Reproducibility and safety** | Content-derived model IDs, `use` path allowlists and `out/`-only MCP exports |

## Kernels

| Kernel | Role | Highlights |
|---|---|---|
| **OCCT 8.0.2 / B-rep** (default) | Exact solids and STEP delivery | B-rep primitives/booleans, native `slice`, native section booleans/transforms/fillet/chamfer, round/miter/bevel/square `offset`, HLR `project`, `hole`/`thread`/`thread-rod`, `loft`/`sweep`, ID/index face-edge selection, STEP import/export |
| **Manifold / mesh CSG** (`--kernel manifold`) | Fast fallback and no-OCCT builds | Mesh booleans, Minkowski fillet/chamfer/shell, section booleans/offsets/projection, hull; no STEP, HLR, B-rep topology IDs, `thread` or `thread-rod` |

## Ling in practice

```ling
(part "phone-stand"
  (param pw 78 "phone width")
  (param gap 8 "side gap")
  (param depth 90 "base depth")
  (param base-t 6 "base thickness")
  (param cable true "leave a cable hole")

  (define width (+ pw (* 2 gap)))
  (define slab (box [width depth base-t]))
  (define lip (move [0 0 base-t] (box [width 6 15])))
  (define back (move [0 (- depth 6) base-t] (box [width 6 85])))
  (if cable
    (subtract (union slab lip back)
      (move [(/ width 2) (- depth 3) (+ base-t 18)]
        (rotate [90 0 0]
          (cylinder :h 8 :r 5 :center true :seg 32))))
    (union slab lip back)))
```

The standard library in `lib/std.ling` includes `enclosure`, `phone-stand`, `bracket`, `cup` and `gear`; `lib/mech.ling` adds `flange`, `shaft`, `bushing`, `spacer`, `washer`, `hex-nut` and `keyed-shaft`. Parameters accept `:tol 0.1` (or `:tol 0.1mm`) symmetric tolerance metadata, exposed in model `params` and IR JSON.

## Local CG workbench

```bash
./target/release/lingmo serve
# open http://127.0.0.1:4317/
```

The workbench uses a Bambu Studio-inspired layout: examples and Ling source on the left, a Three.js 3D viewport in the center, and model/render/AI inspectors on the right. The AI tab supports DeepSeek, Qwen (DashScope compatible mode), Zhipu GLM, Kimi/Moonshot and custom OpenAI-compatible endpoints; the model only generates Ling source, and the local engine compiles, validates, builds and renders it. API keys stay in local browser storage and are forwarded only through `/api/ai/chat`. See [docs/WORKBENCH.md](docs/WORKBENCH.md).

![LingMo CG workbench](docs/assets/workbench.png)

OBJ and GLB character/prop assets can be placed with `import-obj` / `import-glb` and mixed with `paint` CAD parts in a `scene`; see [examples/cg-scene.ling](examples/cg-scene.ling) and [examples/cg-scene-glb.ling](examples/cg-scene-glb.ling). GLB supports node hierarchy and TRS/matrix transforms; `:split true` returns named parts (`robot/head`, `robot/torso`, ...) that can be flattened into a scene for per-part color and material. Each primitive's `pbrMetallicRoughness.baseColorFactor` is converted to per-vertex colors; an explicit `:color` overrides material color. The example `robot.glb` is a multi-material, part-colored character. This is asset import and object splitting, not procedural character modeling.

The parameter panel lists every `param`; editing a number, boolean, string or vector re-runs the model with `params`. The CG examples expose `robot-turn` and `robot-z` so the imported character can be reoriented and raised interactively.

The model inspector exposes STL/OBJ/GLB export links (plus STEP/SVG when a B-rep exists). GLB export preserves normals and per-vertex colors, converts Z-up to glTF Y-up, writes millimetres and records `asset.extras.units=mm`; material presets, UVs and skinning are not exported.

The "导入资产 / Import asset" button accepts a local `.glb` or `.obj`, uploads it to `out/uploads/`, and inserts the matching `import-glb` / `import-obj` form into the first `scene` of the current source. Uploads require the `X-LingMo-UI: 1` header, are limited to 32 MB, and are written with a sanitized filename. If there is no `scene`, the snippet is copied to the clipboard instead of editing the source.

The object/part panel groups `robot/head` style names into a collapsible tree. Clicking a part highlights its mesh range in the viewport using `partRanges` from `/mesh`. After selecting a mesh part, the "selected object transform" section edits incremental translate, XYZ rotation and scale; `/api/run` accepts `partTransforms`, re-renders and re-exports, and the model ID includes the transforms. These edits are live overrides and are **not written back to Ling source**; CAD solids still need source-level transforms.

The current workbench is still a parametric CAD/render client, not a full CG suite: character sculpting, rigging/animation, FBX/external glTF asset import, editable scene hierarchies, UVs and node materials are not implemented yet.

## Text / reference image / photo / video → model and commercial render

The installed `product-360-reconstruct` skill closes the loop from a brief or media to a parametric model and commercial renders:

```text
text brief / reference images / photos / video
  → brief.md (requirements, assumptions, feature checklist, scale evidence)
  → frame extraction or image sheets → scale and feature estimates
  → Ling blockout → renders at reference angles
  → commercial render (material, ground shadow, high resolution)
  → parameter iteration → 360° turntable + STL/OBJ/GLB + report
```

It refuses to pretend that a text brief or a single image determines hidden geometry or absolute scale. Without a reference dimension, it delivers a proportion model marked "scale uncalibrated".

A worked text-only example: [examples/briefs/desk-charger.md](examples/briefs/desk-charger.md) (brief) and [examples/desk-charger.ling](examples/desk-charger.ling) (model), rendered as a commercial product shot:

![Text-prompt desk charger](docs/assets/desk-charger-hero.png)

## Quick start

Requirements: Rust 1.85+, CMake, a C++ compiler and network access for the prebuilt OCCT download on the first build.

```bash
# Clone and build (default OCCT kernel)
git clone https://github.com/orlando3535/lingmo.git
cd lingmo
cargo build --release

# Run a model
./target/release/lingmo run examples/gear.ling --set teeth=16 --set r=36

# Render a four-view sheet
./target/release/lingmo render examples/gear.ling --view sheet --out out/gear-sheet.png

# Export a three-view + mid-section engineering drawing (SVG; OCCT includes dashed hidden lines)
./target/release/lingmo export examples/flange.ling --format svg --out out/flange-drawing.svg

# Export a GLB scene with normals and vertex colors
./target/release/lingmo export examples/cg-scene-glb.ling --format glb --out out/cg-scene-glb.glb

# Run the MCP server for an AI client
./target/release/lingmo mcp

# Local CG workbench + HTTP API
./target/release/lingmo serve
```

Windows users should use MSYS2 UCRT64; detailed instructions, including the OCCT linker workaround, are in the [Chinese README](./README.md#quickstart). `cargo build --release --no-default-features` builds the Manifold-only fallback.

## Download

Prebuilt Windows x64 binaries are published on [GitHub Releases](https://github.com/orlando3535/lingmo/releases). Linux and macOS builds currently come from source.

## Examples

| Phone stand | Gear | Enclosure | Flange (mech library) |
|---|---|---|---|
| ![phone-stand](docs/assets/phone-stand.png) | ![gear](docs/assets/gear.png) | ![enclosure](docs/assets/enclosure.png) | ![flange](docs/assets/flange.png) |

Example engineering drawing: [docs/assets/flange-drawing.svg](docs/assets/flange-drawing.svg). The [ADT example](examples/adt.ling) covers `datatype` constructors and `match`; the [functions example](examples/functions.ling) covers recursion and first-class function values, the [lambda example](examples/lambdas.ling) covers anonymous functions passed as values, the [closure example](examples/closures.ling) returns a closure that captures a function parameter, and the [two-tone example](examples/two-tone.ling) shows per-part colors with `paint`/`scene`.

## Architecture

```text
Ling source / parameters
        │
        ▼
parser → compiler → geometry-kind + dimension checks → feature-graph IR
        │
        ▼
BytecodeEvaluator (default) / GraphEvaluator ── NodeCache (content-addressed)
        │
        ▼
builtins → Kernel trait → OcctKernel (default) / ManifoldKernel
        │
        ▼
mesh + metrics + geometry hash → renderer / exporters / HTTP / MCP / CLI
```

## Current limits and roadmap

- Native 2D hull is not implemented. OCCT 2D `offset` supports native round/miter/bevel/square joins; bevel/square are built with `BRepFilletAPI_MakeFillet2d`, which processes line/arc boundaries but not B-spline edges.
- Standalone `loft`/`sweep` currently accept single-loop sections; `sweep` paths are 3D polylines.
- `thread` is a simplified triangular B-rep internal thread, and `thread-rod` is the corresponding simplified external-thread rod; neither is an ISO tolerance-certified thread.
- Topology selection supports direction, normal, nearest point, ID, index and semantic names (`top`/`bottom`/`front`/`back`/`left`/`right`, plus `x`/`y`/`z` axis aliases and Chinese up/down/front/back/left/right aliases for faces). User-defined topology names are not implemented.
- No full assembly graph or multi-constraint solver (only a point/axis `mate` alignment primitive), sketch constraints or multi-colour assemblies. Engineering drawing export is a three-view HLR SVG plus an unhatched mid-Z SECTION A-A: OCCT adds dashed hidden lines, Manifold only has visible outlines; no hatching, GD&T, dimension chains or automatic tolerance placement. `:tol` appears in a parameter table.
- Render materials are procedural PBR-style approximations (metallic/roughness/Fresnel plus a procedural environment reflection), not HDRI or path-traced PBR; the ground shadow is a screen-space cast approximation plus a tighter contact layer (skipped for transparent backgrounds), with no shadow map, ambient occlusion, global illumination or depth of field. `paint`/`scene` support per-part colors and material presets, but no textures/UV or per-face materials.
- A single reproducible Blender benchmark now exists (a flange, same camera/size; no HDRI, no floor and approximate lighting); see [docs/BLENDER.md](docs/BLENDER.md) and [benchmarks/blender](benchmarks/blender/README.md). It is not a comprehensive pixel benchmark and does not prove superiority over Blender.
- The local CG workbench supports OBJ and GLB mesh assets (GLB with node hierarchy/TRS, flat node splitting and baseColor vertex colors), a path-based object tree with selection highlight, and live incremental transforms for selected mesh parts. It is still not a full CG suite: character sculpting, rigging/animation, FBX/external glTF, editable scene hierarchies, a 3D transform gizmo, source-persisted transform editing, textures/UVs, metallic-roughness materials and node materials are not implemented. The AI assistant only generates Ling source and requires a user-supplied model API key.
- Runtime-tagged ADT variants, `datatype` constructors, `match`, top-level first-class function values, anonymous `lambda`, closures (including nested closures), direct recursion and block-level mutual/forward recursion are implemented. Generics/static type parameters and further bytecode optimizations are still on the roadmap.

See [docs/ROADMAP.md](docs/ROADMAP.md) and the Chinese [Current limits](./README.md#limits) for details.

## Documentation

The detailed documentation is primarily in Chinese:

- [README (Chinese)](./README.md)
- [AI manual](docs/ai-manual.md)
- [Language specification](docs/LANGUAGE.md)
- [Engine design](docs/ENGINE.md)
- [Architecture](docs/ARCHITECTURE.md)
- [Protocol](docs/PROTOCOL.md)
- [CG workbench and domestic-model providers](docs/WORKBENCH.md)
- [Mechanical parts library](docs/MECHANICAL.md)
- [Roadmap](docs/ROADMAP.md)
- [Changelog](./CHANGELOG.md)

## Contributing and license

Issues and pull requests are welcome. Read [CONTRIBUTING.md](./CONTRIBUTING.md), [AGENTS.md](./AGENTS.md), [SUPPORT.md](./SUPPORT.md) and [SECURITY.md](./SECURITY.md) first. Security reports should use private vulnerability reporting.

LingMo is released under the **MIT License**; see [LICENSE](./LICENSE). Manifold, OCCT, cadrum and Rust crate notices are in [THIRD_PARTY_NOTICES.md](./THIRD_PARTY_NOTICES.md).
