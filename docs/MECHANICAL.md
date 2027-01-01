# 机械零件库（mech）

`lib/mech.ling` 是随引擎提供的基础机械零件库。用法：

```ling
(use "mech")
(part "flange"
  (flange :od 80 :bore 30 :thickness 8
    :bolt-circle 60 :bolt-count 6 :bolt-d 8))
```

生成三视图工程图：`lingmo export examples\flange.ling --format svg --out out\flange-drawing.svg`；示例见 [docs/assets/flange-drawing.svg](assets/flange-drawing.svg)。

完整示例见 [examples/flange.ling](../examples/flange.ling)：

![flange](assets/flange.png)

所有尺寸单位为 mm，角度单位为度。库内参数使用 `:tol` 声明 ± 工程公差元数据（例如 `:tol 0.2` 或 `:tol 0.2mm`）；这些公差进入模型 `params` 和 IR JSON，并在工程图 SVG 的参数公差表中展示，尚未做尺寸链分析或自动尺寸标注。

## 组件

| 组件 | 主要参数 | 说明 |
|---|---|---|
| `flange` | `od` 外径，`bore` 中心孔径，`thickness` 厚度，`bolt-circle` 螺栓孔中心圆直径，`bolt-count` 数量，`bolt-d` 孔径，`seg` 分段 | 带中心孔和可选圆周螺栓孔阵列的圆法兰；`bolt-count 0` 时只保留中心孔 |
| `shaft` | `d1/l1` 第一段直径/长度，`d2/l2` 第二段直径/长度，`seg` 分段 | 两段阶梯轴，沿 Z 从 0 延伸；使用并集，无轴肩圆角 |
| `bushing` | `od/id/length` 套筒尺寸，`flange-d/flange-t` 法兰尺寸，`seg` 分段 | 带底部法兰的衬套；贯穿内孔 |
| `spacer` | `od/id/length`，`seg` | 空心隔套 |
| `washer` | `od/id/thickness`，`seg` | 平垫圈 |
| `hex-nut` | `af` 对边宽度，`thickness`，`bore` 中心孔径，`seg` | 正六角螺母；六边形拉伸体切除通孔 |
| `keyed-shaft` | `d` 轴径，`length`，`key-w` 键槽宽，`key-depth` 键槽深，`seg` | 圆轴 + 沿 +X 方向的直通矩形键槽（用精确 B-rep 布尔切除，非圆角键槽） |

## 约束与边界

- 每个组件都用 `assert` 检查关键尺寸关系，例如法兰螺栓孔不能与中心孔相交、不能超出外圆。
- `flange` 的螺栓孔阵列由 `ring` 生成，数量由 `bolt-count` 控制；它不是标准螺栓孔表，也不做螺栓/螺母配合。
- `hex-nut` 是几何外形，不是带标准螺纹的螺母；`keyed-shaft` 的键槽为矩形直槽，不含圆角或标准键配合。
- 这些零件是 Ling 参数化几何示例，不是 ISO/DIN 标准件认证目录。公差是声明性元数据，不会自动改变几何或参与装配约束求解。
- 需要精确 B-rep 和 STEP 时使用默认 OCCT 内核；需要快速回退或 Minkowski 特征时使用 `--kernel manifold`。

## 扩展约定

新增机械组件时：

1. 使用 `param` 暴露可调尺寸，并给关键尺寸加 `:tol`；
2. 用 `assert` 检查会导致空几何或自相交的尺寸组合；
3. 在 `tests/engine.rs` 的 `mechanical_library_components` 中加入构建/体积/包围盒测试；
4. 在 `tests/occt.rs` 的 `occt_standard_library_examples_build` 中覆盖 OCCT 路径；
5. 更新本文件、README、`docs/ROADMAP.md` 和 `CHANGELOG.md`。
