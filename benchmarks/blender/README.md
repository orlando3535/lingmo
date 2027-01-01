# Blender benchmark (LingMo v0.43.0 baseline)

This is a **single-scene, honest baseline comparison** between LingMo's software renderer and Blender 5.3.1 Cycles. It is not a tuned commercial studio and not a pixel-identical scene.

## Scene

- Model: `examples/flange.ling` (OCCT B-rep -> STL export)
- Camera: LingMo `iso` orthographic `(1, -1, 1)`, Z up, 1200×900
- Base color: `#5b8def`
- Material: LingMo `metal` preset; Blender Principled BSDF `metallic=0.85`, `roughness=0.28`
- Background: `#f4f6fb`, no floor, no ground shadow
- LingMo: `material=metal`, `environment=studio`, `no-gradient`, `no-shadow`
- Blender: Cycles CPU, 64 samples, denoising, key/fill/rim area lights

The Blender setup approximates LingMo's three light directions and studio; it is not an exhaustive Blender product-shot setup (no HDRI, no tuned studio rig, no floor).

## Results

| | LingMo v0.43.0 | Blender 5.3.1 |
|---|---|---|
| Engine | software rasterizer | Cycles CPU, 64 samples + denoise |
| Resolution | 1200×900 | 1200×900 |
| Total process time (median of 3) | **0.608 s** (CLI build + render) | **20.161 s** (17.835 s render + startup/import) |
| Image | `docs/assets/benchmark-flange-lingmo.png` | `docs/assets/benchmark-flange-blender.png` |

![LingMo vs Blender](../../docs/assets/benchmark-flange-compare.png)

The Blender image has softer area-light reflections and path-traced shading; the LingMo image is much faster but uses approximated shading and a procedural environment. **This is a baseline, not proof of superiority in either direction.** LingMo still lacks HDRI/IBL, path tracing, ambient occlusion, and a properly tuned studio comparison.

## Reproduce

```powershell
$lingmo = ".\target\release\lingmo.exe"
& $lingmo export examples\flange.ling --format stl --out out\benchmark-flange.stl
& $lingmo render examples\flange.ling --view iso --width 1200 --height 900 `
  --material metal --environment studio --color "#5b8def" `
  --background "#f4f6fb" --no-gradient --no-shadow `
  --out docs\assets\benchmark-flange-lingmo.png

& "C:\Program Files\Blender Foundation\Blender 5.3\blender.exe" -b `
  --python benchmarks\blender\render_flange.py -- `
  out\benchmark-flange.stl docs\assets\benchmark-flange-blender.png 1200 900
```

The Blender script is version-controlled; the Blender binary is not part of LingMo.
