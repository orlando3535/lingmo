# Changelog

## 0.50.0 — GLB material baseColor import

- GLB import now reads each primitive's `pbrMetallicRoughness.baseColorFactor` and converts linear RGB to sRGB per-vertex colors.
- `combine_part_meshes` prefers mesh vertex colors and falls back to the part color; explicit `(import-glb ... :color ...)` clears material colors so it still overrides.
- `examples/assets/robot.glb` is now a six-node, six-material colored character; `examples/cg-scene-glb.ling` no longer forces the single blue color.
- Added a colored test GLB and `glb_material_colors_are_preserved_and_overridable`; tests: 65 cargo tests.
- Still open: textures/UVs, metallic/roughness factors, FBX/external glTF, source-persisted transforms, 3D gizmo, editable tree hierarchy, rigging/animation.

## 0.49.0 — Live selected-object transforms

- Added `BuildOptions.part_transforms` and `PartTransform`; `/api/run` accepts `partTransforms` keyed by part name.
- Mesh parts can be incrementally scaled → XYZ-rotated (degrees) → translated; transforms feed the model ID hash, renderer, metrics and exporters.
- Workbench object tree selection now shows a “选中对象变换” panel with translate/rotate/scale fields; selection survives parameter and transform rebuilds.
- Transforms are live overrides and are not written back to Ling source; CAD solid parts reject non-identity page transforms with `EDIT_UNSUPPORTED`.
- Validation: finite numbers, positive scale, valid shape; newer runs remove stale overrides for missing parts.
- Workbench build requests now use a run token so stale responses cannot overwrite a newer example/source; the model-name display was restored.
- Tests: 64 cargo tests (new `part_transform_edits_mesh_scene`); HTTP smoke checks a selected GLB node move; Playwright edits a selected robot/head and verifies the model ID changes.
- Still open: FBX/external glTF, source-persisted transform edits, 3D gizmo, editable tree hierarchy, rigging/animation, UVs/node materials.

## 0.48.0 — Object tree and selection highlight

- Added per-part combined-mesh ranges (`ModelSuccess.part_ranges` / `ModelEntry.part_ranges`), exposed as `partRanges` by `/api/model/<id>/mesh`.
- Workbench object/part panel now groups names containing `/` into a collapsible tree (`robot/head`, `robot/torso`, ...).
- Clicking a part row highlights its exact index range in the Three.js viewport; clicking again clears the selection.
- The tree is path-based visual grouping and selection, not an editable engine hierarchy or transform tree.
- HTTP smoke checks `partRanges` coverage; existing OBJ/GLB tests assert ranges align with the combined index buffer.
- Tests: 63 cargo tests; Playwright adds a part-selection check. Still open: FBX/external glTF, editable tree hierarchy, transform gizmo, rigging/animation, UVs/node materials.

## 0.47.0 — Workbench asset upload

- Added `POST /api/assets` for local `.glb` / `.obj` uploads:
  - JSON body with `name` and base64 `data`;
  - requires `X-LingMo-UI: 1` (same local-workbench guard as `/api/ai/chat`);
  - 32 MB decoded / 48 MB body limits;
  - extension allowlist, filename sanitization, collision suffixes and writes under `out/uploads/`;
  - returns a relative `out/uploads/...` path usable by `import-glb` / `import-obj`.
- Workbench source panel now has an “导入资产 / Import asset” button:
  - uploads the selected file and inserts an import form into the first `(scene ...)`;
  - if the source is empty, creates an asset scene; if there is no scene, copies the snippet to the clipboard instead of corrupting the source;
  - re-runs the model after insertion.
- HTTP smoke now checks the workbench header guard, extension rejection, upload, and running an uploaded split GLB.
- Tests: 63 cargo tests; server smoke and Playwright updated. Still open: FBX/external glTF, editable tree hierarchy, transform gizmo, rigging/animation, UVs/node materials.

## 0.46.0 — GLB node splitting

- Added `(import-glb "model.glb" :split true)`: returns a `Scene` of named parts, one per glTF node with geometry; names include the parent path (for example `robot/head`).
- `scene` now accepts nested `Scene` values and flattens them, so a split GLB can be mixed with `paint` parts and per-part colors/materials.
- `load_glb` now reuses the per-node loader and merges nodes when `:split` is not requested; node transforms are still baked, and the flat names are not an editable hierarchy.
- `examples/assets/robot.glb` now contains six named nodes (head/torso/arms/legs); `examples/cg-scene-glb.ling` uses `:split true` and exposes `robot-turn`/`robot-z`.
- Tests: 63 cargo tests; existing GLB test covers split names and triangle counts through the scene flattening path.
- Still open: FBX/external glTF, editable tree hierarchy, transform gizmo, rigging/animation, UVs/node materials.

## 0.45.0 — GLB export and workbench download links

- Added GLB (glTF 2.0 binary) mesh export:
  - POSITION, optional NORMAL, optional COLOR_0 (sRGB→linear) and triangle indices;
  - Z-up→Y-up conversion;
  - millimetre coordinates with `asset.extras.units=mm`;
  - one neutral PBR material; material presets, UVs, skinning and animation are not exported.
- `lingmo export --format glb`, HTTP `/api/model/<id>/export?format=glb`, MCP `ling_export` and `/api/run` links now support GLB.
- Workbench model inspector now shows download links for STL / OBJ / GLB and, when a B-rep exists, STEP / SVG.
- Added `glb_export_roundtrips_geometry_and_colors`; tests: 63 (38 default-engine + 22 OCCT + 3 bytecode).
- Verified exported GLB by re-importing into Blender 5.3.1 (1 mesh object, 268 triangles).
- Still open: FBX/external glTF, editable scene hierarchy, transform gizmo, rigging/animation, UVs/node materials.

## 0.44.0 — Live parameter panel

- Added a workbench parameter panel that reads `model.params` and renders number, boolean, string and vector inputs.
- Editing a parameter re-runs the current source with `params` overrides; example loads, clear and AI source generation reset stale overrides.
- Parameterized `examples/cg-scene.ling` and `examples/cg-scene-glb.ling` with `robot-turn` and `robot-z`, so imported OBJ/GLB characters can be reoriented and raised interactively.
- Updated website/README/workbench/roadmap docs. This is parameter editing, not a 3D transform gizmo or editable scene hierarchy.
- Tests: 62 cargo tests; Playwright verifies the parameter panel re-builds the GLB scene with a new model ID.
- Still open: FBX/external glTF, object transform gizmo, editable scene hierarchy, rigging/animation, UVs and node materials.

## 0.43.0 — GLB mesh assets with node transforms

- Added `(import-glb "path.glb" ...)` for glTF 2.0 binary assets; supports triangle POSITION/NORMAL/indices, node hierarchy, TRS or matrix transforms and Y-up→Z-up conversion.
- GLB parser is dependency-free and intentionally ignores materials, textures, UVs, skinning, animation, morph targets and Draco/meshopt compression (the latter return an explicit error when detected).
- Added `examples/assets/robot.glb`, a synthetic `node-transform.glb`, and `examples/cg-scene-glb.ling`; the workbench example list grows to 14.
- Added GLB tests for node transforms, normalized mesh conversion and missing-file errors; OCCT example coverage now includes the GLB scene.
- Updated README/website/roadmap/language/protocol/workbench docs for OBJ+GLB assets; title remains AI建模.
- Tests: 62 (37 default-engine + 22 OCCT + 3 bytecode).
- Still open for CG/game: FBX/external glTF, editable scene hierarchy, object transform editor, sculpting/rigging/animation, UVs and node materials.

## 0.42.0 — OBJ mesh assets in CG scenes

- Added `(import-obj "path.obj" :name :color :material :translate :rotate :scale)` returning a scene part whose geometry is `PartGeometry::Mesh`.
- Added an OBJ parser for `v`, `vn` and `f` (n-gons triangulated); missing normals are computed as smooth normals. OBJ UVs, material libraries and object names are intentionally ignored.
- `ColoredPart` now carries `PartGeometry::Solid` or `PartGeometry::Mesh`; `paint` gained an optional `:name`.
- Scenes mixing CAD solids and OBJ meshes no longer pretend to have a B-rep: `ModelSuccess.solid` is optional, `model.solid=false`, metrics use the combined mesh, and STEP/SVG links/exports are omitted or rejected while STL/OBJ/rendering still work.
- Added `examples/assets/robot.obj` and `examples/cg-scene.ling`; the workbench parts tree shows names and geometry type.
- Updated CLI/MCP/HTTP export handling for mesh scenes, plus language, protocol, workbench, roadmap and smoke tests.
- Tests: 61 (36 default-engine + 22 OCCT + 3 bytecode).
- Still open for CG/game: GLB/FBX/GLTF, scene hierarchy, transform editor, sculpting/rigging/animation, UVs and node materials.

## 0.41.0 — Local CG workbench and domestic-model AI proxy

- Added an embedded local CG workbench served by `lingmo serve` at `/`: Bambu Studio-inspired layout with examples, Ling source editor, Three.js 3D viewport, model/part inspector, render preview and 360° turntable.
- Added an AI assistant panel with DeepSeek, Qwen (DashScope compatible), Zhipu GLM, Kimi/Moonshot and custom OpenAI-compatible presets.
- Added `POST /api/ai/chat`, a local OpenAI-compatible proxy; API keys are forwarded only from the browser and are not written to the repo or logs.
- Extended `GET /api/model/<id>/mesh` with `colors`, `materials` and `materialPalette`.
- Fixed HTTP query parsing to percent-decode values, so colors such as `%234b5563` reach the renderer correctly.
- Vendored Three.js 0.160.0 and OrbitControls under `web/vendor/` with their MIT license; UI assets are embedded in the binary.
- Added `docs/WORKBENCH.md`, updated protocol/architecture/roadmap/limits and smoke tests; the new UI path is covered by Playwright against a mock OpenAI-compatible provider.
- Tests: 60 cargo tests plus HTTP/MCP smoke; `cargo test --all-targets` and `--no-default-features` pass.
- Still open for CG/game: character sculpting/rigging/animation, OBJ/GLB/FBX asset import, scene hierarchies, UVs and node materials.

## 0.40.0 — Soft contact shadow and first Blender benchmark

- Added a tighter screen-space contact-shadow layer under the existing cast shadow: only triangles near the ground participate in a vertical projection, which is blurred separately and composited with the cast mask.
- Added the first reproducible Blender 5.3.1 Cycles benchmark for a flange at 1200×900, with matching orthographic iso camera, base color, metallic and roughness; median of 3 runs: LingMo 0.582 s vs Blender 20.161 s (17.835 s render), with approximate lighting documented.
- Added `benchmarks/blender/` script and README, plus `docs/assets/benchmark-flange-*.png` comparison assets.
- Tests: 60 (35 default-engine + 22 OCCT + 3 bytecode).
- Still open: HDRI/IBL, ambient occlusion, shadow maps, textures/UV, and a broader multi-scene Blender benchmark.

## 0.39.0 — Per-part material presets

- `paint` now accepts `:material "matte"|"glossy"|"metal"|...`; omitted material inherits the renderer's global material.
- `ColoredPart` records an optional material; `model.parts` exposes per-part color and material.
- `Mesh` gains `materials` (per-vertex palette index, 0 = global) and `material_palette`.
- The renderer resolves per-triangle material presets and applies each part's metallic/roughness/Fresnel/reflection response; color remains per-part.
- Added invalid-material validation and per-part material assertions to the render test; `examples/two-tone.ling` now uses matte + glossy parts.
- Tests: 60 (35 default-engine + 22 OCCT + 3 bytecode).
- Still open: textures/UV, per-face materials, HDRI/IBL, and a real Blender comparison benchmark.

## 0.38.0 — Per-part colors with paint/scene

- Added `(paint color solid)` and `(scene (paint color solid) ...)` for per-part render colors.
- `Value` gains `Painted` and `Scene`; `scene` builds a multi-color render scene while metrics/STEP use the union of the part solids.
- `Mesh` gains optional per-vertex colors; the model concatenates part meshes into a colored render mesh and records `model.parts` / `model.multiColor`.
- The renderer selects base color per triangle from vertex colors (material preset remains global).
- Added `examples/two-tone.ling`; extended render tests to verify both colors appear and invalid scene input is rejected; OCCT builds the example.
- Tests: 60 (35 default-engine + 22 OCCT + 3 bytecode).
- Still open: per-part material presets (not just color), textures/UV, HDRI/IBL, and an actual Blender comparison benchmark.

## 0.37.0 — Environment presets and background gradient control

- Added environment presets `studio` (default), `soft`, `dark` and `none`; they control the procedural reflection environment (sky/floor gradient, key/fill/rim softboxes and gains).
- Exposed environment selection through CLI `--environment`, HTTP `environment=`, and MCP `environment`.
- Exposed the existing background-gradient flag through CLI `--no-gradient`, HTTP `gradient=0`, and MCP `gradient:false`.
- Added render tests for environment changes and invalid environment names.
- Updated the commercial-render guidance in the `product-360-reconstruct` skill.
- Tests: 60 (35 default-engine + 22 OCCT + 3 bytecode).
- Still open: multi-material/per-part colour, HDRI/IBL, ambient occlusion, contact shadows, and an actual Blender comparison benchmark.

## 0.36.0 — Procedural environment reflections and PBR-style material response

- Added a procedural studio environment used for reflections: sky/floor gradient plus key/fill/rim softbox highlights sampled by the reflection vector.
- Added Fresnel, metallic and roughness response to material shading:
  - metallic controls diffuse weight and specular tint;
  - roughness blends sharp environment reflections toward a diffuse average;
  - Fresnel adds grazing-angle reflection.
- Brightened the studio floor in the environment so metals reflect a lit floor instead of a near-black one.
- Existing material presets now carry roughness/reflection values; no CLI/HTTP/MCP schema change was required.
- Extended the render test to verify chrome and metal produce different outputs.
- Added `docs/BLENDER.md`, an honest capability-gap report and benchmark plan. Blender is not installed in this environment, so no same-scene pixel benchmark has been made and no superiority is claimed.
- Tests: 60 (35 default-engine + 22 OCCT + 3 bytecode).
- Still open: HDRI/path-traced PBR, image-based lighting, multi-material/per-part colour and ambient occlusion.

## 0.35.0 — Worked text-prompt modeling example

- Added `examples/briefs/desk-charger.md`, a text-only design brief with explicit assumptions and an uncalibrated-scale statement.
- Added `examples/desk-charger.ling`, a text-derived parametric desk wireless charger model (rounded base, backrest, front lip, charging disc, simplified rear port).
- Added `docs/assets/desk-charger-hero.png`, a commercial-style render (matte, 1600×1200, ground shadow).
- Extended the OCCT library test to build the example on the OCCT kernel; the existing example sweep covers Manifold.
- Linked the worked example from the README (Chinese/English) and from the `product-360-reconstruct` skill.
- Tests: 60 (35 default-engine + 22 OCCT + 3 bytecode).
- Still open: PBR/HDRI/multi-material rendering, and automated evaluation of free-form text-to-model quality.

## 0.34.0 — Text/reference-image AI modeling workflow and commercial renders

- Extended the `product-360-reconstruct` skill to accept pure text briefs, reference images, photos, videos and mixed inputs.
- Added a `brief.md` workflow: product intent, orientation, proportions, feature checklist, material/finish, scale evidence and explicit AI assumptions.
- Added explicit reference-image guidance: single-image limits, style-reference vs product-reference distinction, multi-view sheet/grid usage and hybrid-input priority rules.
- Added a commercial product rendering section: material presets, ground-shadow control, high-resolution hero shots, transparent assets and 360° product renders; documented that materials are lighting-response presets, not PBR/HDRI.
- Updated the skill README, root README, architecture/roadmap/docs, homepage copy and version metadata.
- Tests: 60 (35 default-engine + 22 OCCT + 3 bytecode).
- Still open: PBR/HDRI, multi-material models, physical ground shadows/ambient occlusion, and automated text-to-Ling translation quality evaluation.

## 0.33.0 — Soft ground shadow for product renders

- Added a soft ground shadow to opaque renders: project mesh triangles along the key light to z=min_z, rasterize a shadow mask, box-blur it, and darken the background.
- Shadow is skipped automatically when `transparent` is true; it can be disabled with CLI `--no-shadow`, HTTP `shadow=0`, or MCP `shadow:false`.
- Exposed the shadow control in `RenderOptions`, CLI `render`/`turntable`, HTTP `/render`, and MCP render requests; added it to MCP schemas and response metadata.
- Extended render tests to verify that enabling shadow changes the output.
- Tests: 60 (35 default-engine + 22 OCCT + 3 bytecode).
- Still open: PBR/HDRI reflections, ambient occlusion/global illumination, multi-material models, and the text/reference-image AI skill workflow.

## 0.32.0 — Studio lighting and material presets

- Reworked the software renderer lighting into key + fill + rim studio lighting with per-pixel diffuse, specular and rim terms.
- Added material presets: `product`/`plastic`, `matte`, `metal`/`steel`, `chrome`, `rubber`, `glossy`/`gloss`; metal/chrome tint specular with the model color.
- Exposed `:material` through CLI `render/turntable --material`, HTTP `/render?material=`, and MCP `ling_run`/`ling_set`/`ling_render`.
- Invalid material names return a structured render error listing supported presets.
- Extended render tests to verify material shading changes and invalid-material validation.
- Tests: 60 (35 default-engine + 22 OCCT + 3 bytecode).
- Still open: multi-material/multi-color models, ground shadows, HDRI/environment lighting and a full text/reference-image AI skill workflow.

## 0.31.0 — Mid-plane section view in engineering drawings

- Added `SECTION A-A` to SVG engineering drawings: cut the solid at the mid-Z plane with a half-space box, project the remaining lower half from the top, and label the view.
- The section view is placed in the fourth quadrant of the A4 sheet; when the boolean cut or projection fails, the drawing falls back to the original three views.
- The title block notes the mid-Z cut and that it is unhatched; no GD&T/dimension chains are implied.
- Extended Manifold and OCCT drawing tests to check the section label and note.
- Tests: 60 (35 default-engine + 22 OCCT + 3 bytecode).
- Still open: hatching, GD&T, dimension chains, generics/static type parameters, 2D hull, user-defined topology names and a full assembly solver.

## 0.30.0 — Simplified external thread rods

- Added `thread-rod` for simplified triangular external threads: a minor-diameter cylinder plus a helical triangular ridge, trimmed to the major diameter and exact length.
- Parameters: `:r` major radius, `:length`, `:pitch`, `:tooth` (default `0.6 × pitch`), `:at` start point, `:axis` rod direction, `:seg`; OCCT-only (uses helical sweep).
- Added OCCT test coverage for the external rod's volume and exact bounding size.
- Tests: 60 (35 default-engine + 22 OCCT + 3 bytecode).
- Still open: generics/static type parameters, standard ISO threads, 2D hull, user-defined topology names, full assembly solver, sections/GD&T; external/internal threads remain simplified profiles.

## 0.29.0 — Countersunk holes and more mechanical parts

- Added tapered countersink support to `hole`: `:csink [opening-radius depth]` (alias `:countersink`); it is mutually exclusive with `:cbore`.
- The countersink cutter is a cone frustum from the opening radius down to the hole radius, subtracted using the same OCCT/Manifold solid path as `:cbore`; both kernels support it.
- Added `hex-nut` (regular hexagonal prism with through bore) and `keyed-shaft` (round shaft with a rectangular through keyway) to `lib/mech.ling`, with `assert` checks and `:tol` metadata.
- Extended hole tests on both kernels and added the new mechanical components to engine and OCCT libraries tests.
- Tests: 60 (35 default-engine + 22 OCCT + 3 bytecode).
- Still open: generics/static type parameters, 2D hull, user-defined topology names, full assembly solver, sections/GD&T, standard/external threads.

## 0.28.0 — Semantic topology-name selection

- `fillet` and `chamfer` now accept `:face-name` and `:edge-name` selectors in addition to direction/normal/point/ID/index selectors.
- Added semantic names for `top`/`bottom`/`front`/`back`/`left`/`right`, `x+`/`x-`/`y+`/`y-`/`z+`/`z-`, and Chinese face aliases; edge names also accept `x`/`y`/`z`/`vertical` axis names.
- Face names resolve to `FacesNormal`; edge axis names resolve to `EdgesParallel`; face-like edge names select edges of those faces, reusing the existing kernel selection ABI.
- Invalid names return `VALUE_RANGE` with the supported-name list.
- Extended OCCT selection tests to cover named face/edge selection and invalid names.
- Tests: 60 (35 default-engine + 22 OCCT + 3 bytecode).
- Still open: user-defined topology names, generics/static type parameters, and the geometry/assembly/drawing gaps.

## 0.27.0 — Closures and nested lambdas

- Added lexical function-frame IDs (`frame_id`) and per-function frames; a `lambda` inside a function now captures the function-local bindings it actually uses.
- Added `Closure { function, captures }` IR nodes and capture slots appended to the function frame; function calls pass explicit arguments plus captured values.
- Unused capture slots are skipped by a reachability pass over the lambda body; captures are evaluated when the closure value is created.
- Removed the function-body lambda restriction; nested lambdas and lambdas returned from functions/components are supported.
- Added closure support to both `GraphEvaluator` and the bytecode VM (`MakeClosure`, capture values in function calls), with `Value::Function { function, captures }`.
- Added `examples/closures.ling`; tests cover returned closures, nested closures, captured local `define`s, component-closure captures and Graph/bytecode equivalence.
- Tests: 60 (35 default-engine + 22 OCCT + 3 bytecode).
- Still open: generics/static type parameters and the non-language geometry/assembly/drawing gaps.

## 0.26.0 — Function predeclaration, forward references and mutual recursion

- `compile_block` now predeclares all `defun` forms at the start of a root/part block, so calls can refer to functions defined later in the same block and mutually recursive functions work.
- Added `FunctionDef` placeholders and a `compiled_functions` set; duplicate definitions and declaration/definition arity mismatches are rejected.
- Function bodies still compile in declaration order, preserving capture visibility (a body can use only the top-level/part nodes compiled before it).
- Added engine tests for a call to a function declared later and for even/odd mutual recursion.
- Tests: 59 (35 default-engine + 22 OCCT + 2 bytecode).
- Still open: generics/static type parameters, arbitrary-depth closures, plus 2D hull, named topology selection, full assembly solver, sections/GD&T, more mechanical features.

## 0.25.0 — Anonymous lambda functions

- Added `(lambda (params...) body...)` at top-level, in `part`, and in `component` scopes; it compiles to an anonymous function-table entry and evaluates to a first-class `FunctionRef` value.
- Lambdas can capture compile-time visible top-level/part/component nodes and be passed/returned/stored like named function values.
- Added `function_body_depth`: defining a `lambda` inside a function body is rejected with `CLOSURE_UNSUPPORTED`, because the runtime has no closure environment yet.
- Added syntax/duplicate/collision checks for lambda parameters and the reserved `lambda` name.
- Added `examples/lambdas.ling` and engine tests for captured lambdas, lambdas passed as arguments and the closure-limit error.
- Tests: 58 (34 default-engine + 22 OCCT + 2 bytecode).
- Still open: generics/static type parameters, arbitrary-depth closures, mutual/forward recursion, plus geometry gaps (2D hull, named topology, full assembly solver, sections/GD&T, more mechanical features).

## 0.24.0 — First-class top-level functions and recursion

- Added `defun` for top-level/part functions with positional parameters; functions can capture top-level/part nodes and compile into a Program function table.
- Added IR nodes `Param`, `FunctionRef`, `Call` and `Apply`; `Node` now has a `cacheable` flag and function-dependent nodes are excluded from the cross-build NodeCache.
- Added function calls, first-class function values (function names used as values), `(apply f ...)` and calls through value bindings; function values can be passed, returned and stored in vectors/variants.
- Added runtime self-recursion with a 256-frame call-depth limit and `RECURSION_LIMIT`.
- `GraphEvaluator` and `BytecodeEvaluator` both support function calls and share parameter/call semantics; the bytecode path has new function instructions.
- Added `examples/functions.ling` and tests for recursion, function values passed/returned, geometry functions, captured top-level params, arity and non-callable errors.
- Tests: 57 (33 default-engine + 22 OCCT + 2 bytecode).
- Still open: anonymous lambdas/closures, mutual/forward recursion, generics/static type parameters, plus geometry gaps (2D hull, named topology selection, full assembly solver, sections/GD&T, more mechanical features).

## 0.23.0 — Runtime-tagged ADTs and match

- Added `datatype` declarations for program-level ADT constructors with field counts, plus constructor calls compiled to tagged `variant` nodes.
- Added `match` expressions with constructor patterns, field bindings, a final wildcard `_` arm, compile-time constructor/arity checks and lazy branch selection through `Select`.
- Added `variant`, `variant-tag` and `variant-field` builtins; variants use a string tag plus field values and work across params, vectors, components and cached nodes.
- Constructor names are checked against builtins and existing params/variables/components; patterns reject duplicate bindings and unknown constructors.
- Added `examples/adt.ling` and engine tests for payload selection, wildcard fallback, field access and constructor error codes.
- Tests: 55 (32 default-engine + 22 OCCT + 1 bytecode).
- Still open: generics/static type parameters, first-class functions/closures and runtime recursion.

## 0.22.0 — Hidden HLR lines in engineering drawings

- Added hidden-line HLR export in vendored cadrum (`hlr_hidden_paths` using `OutLineHCompound`/`HCompound`) and `Kernel::hidden_view_paths`.
- Drawing SVG now renders hidden edges as dashed gray lines behind visible outlines; the title block switches between visible-only and visible+hidden notes.
- OCCT drawings include hidden lines; Manifold drawings remain visible-only because its projector has no hidden-line extraction.
- Added an OCCT assertion that a drilled box drawing contains hidden lines. `BRepFillet2d`-agnostic vector drawing behavior is unchanged.
- Tests: 54 (31 default-engine + 22 OCCT + 1 bytecode).
- Still open: native 2D hull, named topology selection, full assembly graph/multi-constraint solver, sections/GD&T/dimension chains, more mechanical features, language generics/ADT and first-class functions/recursion.

## 0.21.0 — Native OCCT 2D bevel and square offsets

- Extended the vendored OCCT face offset to support bevel (join 3) and square (join 4) joins on planar sections: build the mitered offset face, then chamfer selected contour corners with `BRepFilletAPI_MakeFillet2d`.
- Corner selection uses the contour turn sign and offset sign (outer convex for positive, outer concave/hole corners for negative) and per-corner bevel/square distances.
- Native section extrude/revolve now use `BRepPrimAPI_MakePrism`/`BRepPrimAPI_MakeRevol` directly on the Face instead of chaining arbitrary edge maps, which makes native sections with holes and chamfered corners robust.
- Added OCCT assertions for bevel/square volumes on positive/negative, holes, and a circle (no corners).
- `occt_remaining_unsupported_operations_fail_cleanly` now checks native 2D hull (still `KERNEL_UNSUPPORTED`).
- Tests: 54 (31 default-engine + 22 OCCT + 1 bytecode). `BRepFillet2d` handles line/arc boundaries; B-spline outlines are not processed.
- Still open: native 2D hull, named topology selection, full assembly graph/multi-constraint solver, more mechanical features, language generics/ADT and first-class functions/recursion.

## 0.20.0 — Engineering drawing SVG export

- Added `src/drawing.rs`: A4 landscape SVG engineering drawing with TOP/FRONT/RIGHT views, visible HLR outlines, a title block, projected overall dimensions and a parameter `:tol` table.
- Added `Kernel::section_paths` (OCCT native face edges via edge tessellation; Manifold `CrossSection::to_polygons`) and `Kernel::view_paths` for drawing export.
- Added vendored cadrum `hlr_paths`: raw visible HLR outline/sharp edges with NaN-separated open polylines, so side views do not require closed silhouettes (fixes flange FRONT/RIGHT views).
- Exposed drawings through `export --format svg` / `format=svg` / MCP `ling_export` `"svg"`. Earlier `stl`/`obj`/`step` formats are unchanged.
- `ModelSuccess` and the HTTP `ModelEntry` now retain evaluated `ParamRecord`s (including tolerances) so all export paths can produce drawings.
- Drawing output is HLR visible outlines only, with curves discretized in SVG; hidden lines, sections, GD&T and dimension chains are not implemented. Tolerance values appear in a table, not auto-placed on dimensions.
- Tests: 54 (31 default-engine + 22 OCCT + 1 bytecode), including Manifold and OCCT drawing tests.
- Still open: OCCT-native 2D bevel/square offset and 2D hull, named topology selection, full assembly graph/multi-constraint solver, more mechanical features, language generics/ADT and first-class functions/recursion.

## 0.19.0 — Parameter tolerances and mechanical parts library

- `param` and component parameter declarations now accept an optional `:tol`/`:tolerance` symmetric length tolerance (mm), including unit suffixes such as `:tol 0.1mm`.
- Tolerance metadata is carried on `ParamBinding`/`ParamRecord`, written to model `params`, and included in IR JSON (`lingmo ir`). It is metadata only: not yet drawn or analysed as a dimension chain.
- Rejected negative tolerances (`VALUE_RANGE`) and non-length tolerance literals (`PARAM_SYNTAX`).
- Added `lib/mech.ling`: `flange`, `shaft`, `bushing`, `spacer`, `washer` with dimensions, asserts, optional bolt circles and `:tol` metadata.
- Added `examples/flange.ling`; the mechanical library is covered by Manifold-engine and OCCT tests.
- Tests: 52 (30 default-engine + 21 OCCT + 1 bytecode).
- Still open: native 2D bevel/square offset, 2D hull, names, full assembly graph/multi-constraint solver, engineering drawings/dimension chains, more mechanical features, generics/ADT, first-class functions/recursion.

## 0.18.0 — Point/axis assembly mate

- Added the `mate` builtin: aligns a source point/axis on a solid to a target point/axis, with optional `:roll` and `:flip`.
- Implemented the rigid solve in `builtins.rs` with a shortest-arc quaternion and XYZ Euler extraction (including gimbal-lock handling), then applied it through the existing `Kernel::rotate_solid`/`translate_solid`; works on both OCCT and Manifold.
- Added compiler geometry-type and dimension checks (`:from`/`:to` Length, `:axis`/`:to-axis` dimensionless, `:roll` Angle).
- Added Manifold-engine and OCCT tests for translation, axis alignment, roll, flip and zero-axis rejection.
- Tests: 50 (28 default-engine + 21 OCCT + 1 bytecode).
- This is a single point/axis mate primitive; a full assembly graph, part instances and a multi-constraint solver are still open. Also open: native 2D bevel/square offset, 2D hull, names, drawings/tolerances, full mechanical library, generics/ADT, first-class functions/recursion.

## 0.17.0 — Bytecode VM execution backend

- Added `src/bytecode.rs`: the feature-graph IR is compiled into per-node instruction blocks and executed by a stack VM with call frames.
- Preserves lazy `Select`, ordered `Seq`/assertions, local memoization, and the existing content-addressed `NodeCache`; default engine evaluation now uses the bytecode VM.
- Retained `GraphEvaluator` as a reference/regression implementation.
- Added a dedicated evaluator-equivalence test comparing solid volume, evaluated node count, cache hits, and cache misses between the tree evaluator and the VM.
- Tests: 48 (27 default-engine + 20 OCCT + 1 bytecode), adding the bytecode/tree equivalence test.
- Still open: first-class functions/recursion and generics/ADT; names for topology; 2D bevel/square offset and 2D hull; curved sweep paths; holed loft/sweep; assemblies/drawings/tolerances/library.

## 0.16.0 — Topology ID and index selection

- Added `(edge-ids solid)` and `(face-ids solid)` builtins returning OCCT TShape handles for the current build.
- Added `:edge-id`, `:face-id`, `:edge-index`, and `:face-index` selectors to `fillet`/`chamfer`; selectors are mutually exclusive with the existing direction/normal/point selectors.
- `solids_from` now returns shallow copies, preserving TShape IDs across separate builtin calls on the same solid node. IDs remain build-local handles, not persistent names.
- Added compiler checks for the ID query builtins and dimension handling for their vector results.
- Tests: 47 (27 default-engine + 20 OCCT), adding one-edge fillet by index, face-index vs face-normal equality, selecting all edges/faces by queried IDs, and out-of-range selection errors.
- Still open: names for topology, 2D bevel/square offset, 2D hull, curved sweep paths, holed loft/sweep, assemblies/drawings/tolerances/library, generics/ADT, functions/recursion and bytecode.

## 0.15.0 — Simplified internal thread feature

- Added `(thread solid :r 3 :pitch 1.5 :depth 10 :at [x y z] :axis [0 0 1] :through false :tooth 0.9)`.
- The feature cuts a major-diameter hole and unions a helical ridge made by sweeping a closed triangular profile along an OCCT helix with `Frame::Torsion`. `:tooth` defaults to `0.6 × pitch`, and `:through`/`:depth` follow the `hole` conventions.
- The thread is an exact B-rep of a simplified triangular profile, not an ISO tolerance-certified thread; it is currently available only on the OCCT kernel.
- Added chainable `Kernel::sweep_helix` and compiler/dimension checks for `thread`.
- Tests: 46 (27 default-engine + 19 OCCT), adding blind, through, side-axis thread checks and a missing-pitch error check.
- Still open: 2D bevel/square offset, 2D hull, per-ID/name selection, curved sweep paths, holed loft/sweep, assemblies/drawings/tolerances/library, generics/ADT, functions/recursion and bytecode.

## 0.14.0 — Hole feature

- Added `(hole solid :r 3 :depth 10 :at [x y z] :axis [0 0 1] :through false :cbore [r depth])`.
- `:at` is the opening point on the surface and `:axis` is the outward surface normal; the hole cuts along `-axis`. Blind holes use `:depth`; `:through true` sizes the cutter from the solid bounding box; `:cbore [r depth]` adds a counterbore.
- The feature is built from exact cylinder/boolean operations and works on both OCCT and Manifold kernels.
- Tests: 45 (27 default-engine + 18 OCCT), adding blind, through, counterbore, and side-hole tests on both kernels.
- Still open: threads, 2D bevel/square offset, 2D hull, per-ID/name selection, curved sweep paths, holed loft/sweep, assemblies/drawings/tolerances/library, generics/ADT, functions/recursion and bytecode.

## 0.13.0 — Standalone sweep language operation

- Added `(sweep profile :path [[x y z] ...] :frame "fixed" :up [0 0 1])` with OCCT B-rep sweeping.
- Aligns the two-dimensional profile normal to the first path tangent and translates it to the path start. The path is an open 3D polyline (at least two points, no consecutive duplicates); `:frame` supports `fixed`, `torsion`, and `up`.
- Supports single-loop profiles and native single-wire faces; holes, multiple contours, and multi-face sections return `KERNEL_UNSUPPORTED`.
- Added compiler geometry-kind checks and `sweep` type inference; `:path` coordinates are validated at runtime.
- Tests: 43 (26 default-engine + 17 OCCT), adding circle/square/offset/X-axis/native-profile sweeps, multi-segment and up-frame sweeps, and missing-path error handling.
- Still open: 2D bevel/square offset, 2D hull, per-ID/name selection, holes/threads, curved sweep paths, holed loft/sweep, assemblies/drawings/tolerances/library, generics/ADT, functions/recursion and bytecode.

## 0.12.0 — Standalone loft language operation

- Added `(loft sec0 sec1 ... :z [z0 z1 ...] :ruled false)` with OCCT B-rep lofting. Sections are placed at explicit Z heights.
- Supports single-loop sections: primitive square/circle/poly loops and native single-wire faces; the kernel rejects holes, multiple contours, and multi-face sections with `KERNEL_UNSUPPORTED`.
- Added compiler geometry-kind checking (`all positional args must be Section`), `loft` type inference, and Length checking for `:z`.
- Added cadrum `Face::wire_count` for the native single-loop check.
- Tests: 42 (26 default-engine + 16 OCCT), adding square, circle, and native-slice-section loft tests.
- Still open: 2D bevel/square offset, 2D hull, per-ID/name selection, holes/threads, sweep, holed loft, assemblies/drawings/tolerances/library, generics/ADT, functions/recursion and bytecode.

## 0.11.0 — Native HLR projection

- The prebuilt OCCT distribution omits `TKHLR`, so vendored OCCT 8.0.2 HLR sources (HLRBRep, HLRAlgo, HLRTopoBRep, Contap, Intrv, TopBas, TopCnx) and the required TKGeomAlgo template includes are compiled into cadrum.
- Added `Solid::project_face` and FFI `project_face`. It runs `HLRBRep_Algo`, extracts `OutLineVCompound` (falling back to visible sharp edges), connects projected edges into closed wires, selects the outer loop by area, and classifies inner loops as holes only when a vertical ray through their centroid misses the solid. Face boundaries remain exact HLR curves.
- Section `project` now returns a native section and composes with `extrude`/`revolve`, native section booleans, transforms, fillet/chamfer, and round/miter offset.
- Tests: 41 (26 default-engine + 15 OCCT), adding box, cylinder, through-hole, boss, and sphere projections.
- Known limit: nested island-in-hole topologies can misclassify loop containment; HLR is on the OCCT kernel only.
- Still open: native 2D bevel/square offset, 2D hull, per-ID/name selection, holes/threads, standalone loft/sweep, assemblies/drawings/tolerances/library, generics/ADT, functions/recursion and bytecode.

## 0.10.0 — Native OCCT 2D round/miter offset

- Added `Face::offset` to the vendored cadrum binding. It offsets each face wire with `BRepOffsetAPI_MakeOffset` (`GeomAbs_Arc` for round, `GeomAbs_Intersection` for miter) and rebuilds the face with its holes.
- Section `offset` with `join: "round"` (default) or `"miter"` now produces native OCCT sections, including native sections originating from `slice`/booleans. Positive offsets grow, negative offsets shrink; holes offset in the opposite direction.
- `join: "bevel"`/`"square"` still use the Manifold path for primitive sections and reject native-only sections; OCCT's `MakeOffset` has no equivalent bevel/square join.
- Tests: 40 (26 default-engine + 14 OCCT), adding native round/miter offsets, inward offset, offset with a circular hole, and offset of a native slice section.
- Still open: native 2D bevel/square offset, 2D hull, `project`, per-ID/name selection, holes/threads, standalone loft/sweep, assemblies/drawings/tolerances/library, generics/ADT, functions/recursion and bytecode.

## 0.9.0 — Native OCCT 2D transforms, fillet and chamfer

- Section `translate`/`rotate`/`scale`/`mirror` now use temporary prisms + OCCT transforms + native slice instead of Manifold; they produce native sections.
- Section `fillet`/`chamfer` now fillet/chamfer the vertical corner edges of the temporary prism and slice back to native faces. Circular seams are excluded by face-adjacency filtering; a circle is left unchanged.
- All these operations chain with native 2D booleans and `extrude`/`revolve`.
- Tests: 39 (26 default-engine + 13 OCCT), adding 2D fillet/chamfer, transforms, slice transform and boolean→fillet chaining.
- Still open: `project`, native 2D offset and hull, per-ID/name selection, holes/threads, standalone loft/sweep, assemblies/drawings/tolerances/library, generics/ADT, functions/recursion and bytecode.

## 0.8.0 — Native OCCT 2D booleans

- OCCT section `union`/`subtract`/`intersect` now run natively: each section is extruded into a temporary prism, the exact 3D OCCT boolean is performed, and the result is sliced back into native OCCT faces. The resulting section keeps native faces (including holes).
- Native sections can now be chained through booleans and then `extrude`/`revolve`. Scalar section transforms and `fillet`/`chamfer`/`offset` still use their existing paths for non-native sections and reject native-only sections.
- Tests: 38 (26 default-engine + 12 OCCT), adding native union/subtract/intersect and a chained union→subtract case.
- Still open: `project`, native 2D offset/fillet/chamfer and native section transforms, per-ID/name selection, holes/threads, standalone loft/sweep, assemblies/drawings/tolerances/library, generics/ADT, functions/recursion and bytecode.

## 0.7.0 — Native OCCT slice sections

- `slice` on the OCCT kernel now extracts real cap faces from a half-space intersection; sections are stored as native `Face` handles, including holes. No mesh approximation is involved.
- Native sections can be used directly by `extrude` and `revolve` (simple paths). Section booleans, offset, fillet/chamfer, transforms and hull still reject native-only sections until the next binding/feature increment; their Manifold paths are unchanged for primitive sections.
- `Face::shallow` was added to the vendored cadrum binding to retain native section faces.
- Tests: 37 (26 default-engine + 11 OCCT), adding box/cylinder/annulus slices and slice-to-revolve equivalence. `project` remains the only `KERNEL_UNSUPPORTED` geometry operation.
- Still open: `project`, OCCT-native 2D booleans/offset/fillet, ID/name selection, holes/threads, standalone loft/sweep, assemblies/drawings/tolerances/library, generics/ADT, functions/recursion and bytecode.

## 0.6.1 — Point-based edge/face selection

- Added `:edge-point` and `:face-point` selectors for OCCT `fillet`/`chamfer`: they pick the closest edge or face to a world-space point, in addition to the existing direction/normal filters.
- `EdgeSelection` gained `EdgesNear` and `FacesNear`; Manifold still returns `KERNEL_UNSUPPORTED` for filtered selection.
- Tests remain 36; the OCCT selection test now covers point-selected edge and face fillets.
- Still open: slice/project/native 2D, arbitrary ID/name selection, holes/threads, standalone loft/sweep, assemblies/drawings/tolerances/library, language type/function/recursion work.

## 0.6.0 — Vendored OCCT binding extension and non-uniform solid scaling

### Binding extension
- Vendored `cadrum` 0.9.3 under `vendor/cadrum` (path dependency) so LingMo can expose OCCT APIs missing from the published crate.
- Added `transform_scale_nonuniform` (C++/cxx bridge) using `BRepBuilderAPI_GTransform` and exposed `Solid::scale_nonuniform`.
- Added `Error::Transform`; changed `shape_bounding_box` to `BRepBndLib::AddOptimal` so B-spline results report tight bounds.
- OCCT `scale` now supports non-uniform factors. It is exact for planar/polyhedral geometry; OCCT converts curved surfaces to B-splines, so non-planar results carry OCCT's approximation (documented; not hidden as exact).
- Tests: 36 (26 default-engine + 10 OCCT), adding non-uniform box/cylinder scaling and keeping slice/project as explicit unsupported checks.

### Still open
- `slice`, `project`, and OCCT-native 2D booleans/offset/fillet still require further binding extensions (`BRepAlgoAPI_Section`, HLR, face/top-level offset) and a native section representation.
- Arbitrary edge/face picking, holes/threads, standalone loft/sweep, assemblies, drawings, tolerances, mechanical library, generics/ADT, first-class functions/recursion and bytecode remain open.

## 0.5.0 — OCCT loft extrusion, hull, and selective fillet/chamfer

### OCCT backend
- `extrude` now supports `:twist`, `:scale` (scalar or `[sx sy]`) and `:div` via multi-section B-rep lofts (`Solid::loft`). Holes are subtracted as lofted solids. Uniformly scaled circles stay analytic circles; non-uniformly scaled circles are polygonized.
- `hull` of solids is no longer `KERNEL_UNSUPPORTED`: convex hull is computed from the tessellated vertices and rebuilt as a planar-faced B-rep solid (`Face::face` + `Solid::sew`). It is exact for polyhedral inputs and follows the tessellation for curved inputs.
- `fillet` / `chamfer` accept `:edge-axis [x y z]` (select edges parallel to a vector) and `:face-normal [x y z]` (select faces by outward normal, then fillet/chamfer their edges). Kernel ABI gained `EdgeSelection` and `fillet_solid_selected` / `chamfer_solid_selected`; Manifold returns a clear `KERNEL_UNSUPPORTED` for filtered selections.
- Tests: 35 (26 default-engine + 9 OCCT), including loft volume checks, hull-to-B-rep, and selective fillet/chamfer.

### Still open
- `slice`, `project`, non-uniform solid scaling, and exact OCCT-native 2D boolean/offset/fillet remain open; they need OCCT API that cadrum 0.9.3 does not expose (`BRepBuilderAPI_GTransform`, section/HLR, `BRepOffsetAPI_MakeOffset`). The current 2D fallback remains Manifold.
- Arbitrary edge/face picking (by ID, position, or name), holes/threads, loft/sweep language ops, assemblies, drawings, tolerances, mechanical component library, generics/ADT, first-class functions/recursion, and bytecode are still not implemented.

## 0.4.0 — OCCT/B-rep backend and STEP I/O

### OCCT/B-rep backend
- Added `src/occt.rs` (`OcctKernel`) using `cadrum` and statically linked OpenCASCADE 8.0.2.
- B-rep primitives: box, cylinder/cone, sphere, torus; boolean union/subtract/intersect (with multi-solid compounds for disjoint pattern arrays); move/rotate/uniform-scale/mirror.
- B-rep features: all-edge fillet/chamfer, shell; metrics, tessellated meshing, genus; STEP import/export.
- Sections are represented by Manifold cross-sections for booleans/offset/fillet, with exact OCCT profiles retained for square/circle/polygon and rigid transforms. Extrude/revolve use exact profiles when available, otherwise planar polygon conversion.
- New `import-step` Ling builtin (alias `step`) for STEP files, requiring an OCCT kernel.
- Kernel selection: `--kernel occt|manifold` (global CLI flag), `LINGMO_KERNEL` environment variable, `Engine::with_kernel`, `Engine::occt()`, `model::select_kernel`.
- STEP export integrated into CLI (`lingmo export --format step`), HTTP (`/api/model/<id>/export?format=step`), MCP `ling_export`, and HTTP/MCP result links when the active kernel supports STEP.
- Kernel-checked tests (`tests/occt.rs`): primitives/booleans/fillet/chamfer/shell, extrude/revolve sections, standard library examples, STEP round-trip and the `import-step` builtin. Unsupported operations return `KERNEL_UNSUPPORTED` cleanly.
- Full test suite: 32 tests (26 default-engine + 6 OCCT).

### Known v1 gaps
- `hull` on solids, `slice`, `project`, non-uniform solid scale and extrude `:twist/:scale/:div` are not implemented in the OCCT backend yet (they return `KERNEL_UNSUPPORTED`).
- 2D section fillet/offset/boolean operations still use Manifold; exact OCCT 2D features are next.
- The default build now enables the `occt` feature, so CLI/`Engine::new()` default to OCCT; `--kernel manifold` / `LINGMO_KERNEL=manifold` / `select_kernel("manifold")` selects the Manifold fallback for still-missing OCCT operations.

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
