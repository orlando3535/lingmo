# LingMo · Ling 语言 AI 速查手册

LingMo（灵模）是面向 AI 的产品建模引擎。Ling 2 会把源码编译成惰性的功能图，再进行增量求值；你用 **Ling** 语言描述模型，引擎返回：
- 结构化结果（体积、表面积、包围盒、质心、三角面数、连通体数量、亏格等）
- 可视图（ISO 或四视图拼图）
- 带 `code` / `hint` / `snippet` 的错误，方便你自我修正

你通过 MCP 直接指挥引擎；不需要写 Python，也不需要打开 GUI。

---

## 1. 最小模型

```ling
(part "box"
  (param w 20 "width")
  (box [w 30 10]))
```

- 默认单位：建模输出以 **mm / 度** 计；也支持 `10mm`、`2cm`、`1in`、`90deg`、`rad`。无单位数字会按位置推断为长度/角度/无量纲，冲突会在编译期报 `UNIT_MISMATCH`（例如旋转角度写成 `90mm`、或 `box [10deg 20 30]`）。
- 坐标系：**Z 向上**。
- 默认放置（与 OpenSCAD 一致）：
  - `box [x y z]`：从原点向 +X/+Y/+Z 展开；` :center true` 时以原点为中心
  - `square [w h]`：从原点向 +X/+Y 展开；` :center true` 时居中
  - `cylinder` / `cone`：底面在 z=0，XY 以原点为圆心；` :center true` 时沿 Z 居中
  - `sphere`：以原点为中心
- 最终结果必须是**三维实体**（Solid）。二维截面必须先 `extrude` 或 `revolve`。

---

## 2. 程序结构

语句（只在顶层 / part / component 体内使用）：
```ling
(param name default "描述" :tol 0.1) ; 可调参数；描述与 :tol 可省略
(define name expr)              ; 局部常量/几何
(component name ...)            ; 定义可复用组件；name 不带引号
(datatype Name (Ctor field ...) ...) ; 注册 ADT 构造器；构造器是程序级名字
(defun name (params...) body...) ; 顶层/part 函数；支持自递归和函数值
(use "std")                     ; 编译期加载库；路径必须是字符串字面量
(part "model-name" ... )        ; 命名模型；最后一条几何表达式为结果
(color "#ffaa00")               ; 设置模型颜色；也支持 orange、silver 等常用名
(paint "#ffaa00" solid)         ; 给分件设置渲染颜色（不改变几何）
(paint "#c8ccd2" solid :material "chrome") ; 给分件设置渲染颜色 + 分件材质
(scene (paint "#111" body) (paint "#f00" accent)) ; 多材质分件场景
(assert cond "失败说明")         ; 自检；失败时返回 ASSERTION_FAILED
```

表达式：
```ling
(if cond then else)             ; 只求值命中的分支
(box [20 30 10])
(union a b ...)
```

组件：
```ling
(component enclosure
  (param w 100 "width")
  (param h 40 "height")
  ...
  (subtract (box [w 80 h]) (box [w-2 78 h])))

(part "case"
  (enclosure :w 120 :h 45))
```
- 组件参数用**关键字**传：`:w 120`；也支持按顺序的位置参数。
- 组件可以调用其他组件；组件调用在编译期**内联进功能图**，因此递归组件会被拒绝（`RECURSION_UNSUPPORTED`）。需要递归时使用顶层/part `defun` 函数（见下）。
- 组件体内最后一条几何表达式是返回值。

ADT 变体（运行时标签化；暂无静态泛型/类型参数）：
```ling
(datatype Shape (Circle r) (Rect w h))

(part "plate"
  (define shape (Rect 80 30))
  (match shape
    ((Circle r) (cylinder :h 5 :r r))
    ((Rect w h) (box [w h 5]))
    (_ (box [1 1 1]))))
```
- `(datatype 类型名 (构造器 字段...) ...)` 注册构造器；构造器名不能与内置操作、参数、变量或组件重名。
- `(match expr ((构造器 字段...) body) ...)` 按标签分支；`_` 必须是最后分支；目前不支持嵌套模式。
- `(variant "tag" field ...)`、`(variant-tag value)`、`(variant-field value index)` 是低层访问器。

注释：`;` 或 `//` 到行尾。`,` 等价于空白。向量写 `[x y z]`。

---

## 3. 几何操作

### 基本实体
| 写法 | 说明 |
|---|---|
| `(box [x y z] :center false)` | 长方体；`cube` 是别名 |
| `(cylinder h r :r2 r :seg 64 :center false)` | 圆柱/圆台；也接受 `(cylinder h r)` |
| `(cone h r1 r2 :seg 64 :center false)` | 圆台，底 r1、顶 r2 |
| `(sphere r :seg 64)` | 球，默认居中 |
| `(torus :r 20 :r2 4 :seg 64)` | 圆环，XY 平面；要求 `r > r2` |

### 二维截面
| 写法 | 说明 |
|---|---|
| `(square [w h] :center false)` | 矩形 |
| `(circle r :seg 64)` | 圆 |
| `(poly [[x y] ...])` | 多边形；至少 3 点，自动闭合 |

### 截面成体
| 写法 | 说明 |
|---|---|
| `(extrude profile :h 10 :twist 0 :scale 1 :center false :div 0)` | 沿 +Z 挤出；OCCT 下支持 `:twist/:scale/:div`（loft 构造），`:scale` 可写 `[sx sy]`；非均匀缩放圆会离散 |
| `(revolve profile :angle 360 :seg 64)` | 绕 Y 轴旋转，结果 Z 为高度；截面 x=半径、y=高度 |
| `(loft sec0 sec1 ... :z [z0 z1 ...] :ruled false)` | 多截面放样；当前 OCCT 仅支持单轮廓截面，带孔/多轮廓返回 `KERNEL_UNSUPPORTED` |
| `(sweep profile :path [[x y z] ...] :frame "fixed" :up [0 0 1])` | 沿三维折线路径扫掠；当前限单轮廓截面，`:frame` 支持 fixed/torsion/up |
| `(hole solid :r 3 :depth 10 :at [x y z] :axis [0 0 1] :through false :cbore [r depth] :csink [r depth])` | 钻孔；`:at` 开口点，`:axis` 外法线；支持盲孔、通孔、圆柱沉孔 `:cbore` 与锥形沉孔 `:csink`（二选一） |
| `(thread solid :r 3 :pitch 1.5 :depth 10 :at [x y z] :axis [0 0 1] :through false :tooth 0.9)` | 简化三角牙型内螺纹孔；仅 OCCT；不是 ISO 公差认证螺纹 |
| `(thread-rod :r 5 :length 20 :pitch 1.5 :tooth 0.9 :at [0 0 0] :axis [0 0 1])` | 简化三角牙型外螺纹圆杆；仅 OCCT；不是 ISO 公差认证螺纹 |

### 布尔
| 写法 | 说明 |
|---|---|
| `(union a b ...)` | 并集 |
| `(subtract a b ...)` | 差集（a 减去后面的） |
| `(intersect a b ...)` | 交集 |
| `(hull a b ...)` | 凸包；OCCT 下是网格顶点凸包重建的平面多面体 B-rep |
| `(slice solid :z 0)` | 水平切片；OCCT 返回原生 B-rep Face 截面（含孔），可继续 `extrude`/`revolve`、原生 2D 布尔、变换、倒圆/倒角、round/miter/bevel/square 偏移；2D hull 暂不支持 |
| `(project solid)` | 沿 Z 向 XY 平面投影；OCCT 用 HLR 可见轮廓返回原生截面（可继续 extrude/revolve/布尔） |
| `(pattern geometry :count 3 :step [20 0 0])` | 线性阵列后求并 |
| `(ring geometry :count 6 :radius 20 :angle 360)` | 圆周阵列；副本位于半径 radius 的圆上 |

布尔运算也适用于二维截面；但实体与截面不能混用。

### 变换（几何体与向量顺序可交换）
| 写法 | 说明 |
|---|---|
| `(move [dx dy dz] geo)` | 平移；截面用二维向量 |
| `(rotate [rx ry rz] geo)` | 旋转；截面传一个角度（绕 Z） |
| `(scale s geo)` | 缩放；s 为正数或对应维度向量；OCCT 下非均匀向量缩放可用，曲面为 OCCT GTransform B-spline 近似 |
| `(mirror [nx ny nz] geo)` | 关于过原点的平面镜像；向量是法线 |
| `(mate solid :from [x y z] :axis [0 0 1] :to [x y z] :to-axis [0 0 1] :roll 0 :flip false)` | 单点/单轴装配对齐：源点/源轴对齐到目标点/目标轴；`:roll` 绕目标轴旋转，`:flip` 反向目标轴；返回刚体变换后的实体 |

### 圆角/倒角/薄壳
| 写法 | 说明 |
|---|---|
| `(fillet geo :r 2 :seg 24)` | 倒圆；OCCT 下可加 `:edge-axis [0 0 1]` 选平行边、`:face-normal [0 0 1]` 选外法线面、`:edge-name "top"` / `:face-name "top"` 语义名称选择（top/bottom/front/back/left/right、x+/x-/y+/y-/z+/z-；边还可用 x/y/z/vertical）、`:edge-point [x y z]` / `:face-point [x y z]` 选最近边/面、`:edge-id` / `:face-id` 或 `:edge-index` / `:face-index`（从 0 开始）选任意边/面 |
| `(chamfer geo :c 1)` | 倒角；同样支持上述全部选择器；截面也可用（无选择器） |
| `(edge-ids solid)` / `(face-ids solid)` | 返回当前构建内 OCCT 边/面的 TShape ID 向量；仅在同一个构建有效，可用于 `:edge-id` / `:face-id` |
| `(shell solid :t 2 :seg 24)` | 封闭抽壳（有壁厚，无开口） |
| `(offset section :d 2 :join "round" :seg 32)` | 仅二维截面偏移；OCCT 下 `"round"`/`"miter"`/`"bevel"`/`"square"` 都走原生路径（`:seg`/`:miter` 不生效）；bevel/square 使用 BRepFillet2d，B-spline 边界可能失败 |

**性能提示**：在默认 OCCT 内核下，`fillet` / `chamfer` / `shell` 是 B-rep 全边精确操作，`fillet`/`chamfer` 还支持 `:edge-axis` / `:face-normal` / `:edge-name` / `:face-name` / `:edge-point` / `:face-point` 筛选。切换到 Manifold（`--kernel manifold` / `LINGMO_KERNEL=manifold`）时，它们使用形态学运算，对复杂形状可能较慢；形态学法只处理**凸**边/凸角，凹边保持尖锐；带筛选器的调用会返回 `KERNEL_UNSUPPORTED`。

### STEP / 内核
| 写法 | 说明 |
|---|---|
| `(import-step "part.step")` | 导入 STEP 并返回实体（多实体取并集）；别名 `step`；需要 OCCT 内核 |
| `(export-step ...)` | 目前没有语言内导出；使用 CLI `lingmo --kernel occt export ... --format step`、HTTP `/export?format=step` 或 MCP `ling_export`；工程图用 `--format svg` / `format=svg` |

OCCT 的 `slice` 已支持（原生 B-rep Face 截面，可 extrude/revolve）；截面布尔、变换、倒圆/倒角、round/miter/bevel/square 偏移已走原生 OCCT 路径；`project` 使用 OCCT HLR 可见轮廓并返回原生截面；独立 `loft` 支持多截面放样，`sweep` 支持三维折线路径扫掠（当前均限单轮廓截面）；`hole` 支持盲孔、通孔、圆柱沉孔和锥形沉孔；`thread` 提供简化三角牙型内螺纹孔，`thread-rod` 提供简化外螺纹圆杆（均仅 OCCT，不是 ISO 认证螺纹）。`hull`、`:twist/:scale/:div` 挤出和非均匀实体缩放已支持（精度边界见 README）；普通截面的 2D hull 仍由 Manifold 计算，原生截面的 2D hull 暂不支持。选择器支持方向、法线、最近点、ID、索引和语义名称（top/bottom/front/back/left/right，x/y/z 轴别名，也支持中文上面/底面/前面/后面/左面/右面）；ID 仅在同一构建内有效，用户自定义命名未实现。装配层已提供单点/单轴 `mate` 刚体对齐，但还没有装配图/多约束求解器。OCCT 和 Manifold 都支持 `mate` 的刚体变换。

### 分件颜色 / scene
| 写法 | 说明 |
|---|---|
| `(paint "#4b5563" solid [:material "metal"])` | 给分件设置渲染颜色和可选分件材质；颜色用 `#RGB/#RRGGBB` 或常用颜色名，不改变几何 |
| `(scene (paint "#111" body) (paint "#f00" accent))` | 多材质分件场景；渲染使用各分件颜色/材质，metrics/STEP 使用分件并集 |

未指定 `:material` 的分件继承渲染器的全局 `material`；没有贴图/UV 或每面材质。几何布尔应在 `paint` 之前完成。`paint`/`scene` 不是新的几何类型，不能传给布尔/变换操作。

### 网格资产 / CG
| 写法 | 说明 |
|---|---|
| `(import-obj "examples/assets/robot.obj" :name "robot" :color "#60a5fa" :material "glossy" :translate [0 0 6] :rotate [0 0 20] :scale 1)` | 导入 OBJ 网格作为分件；先 scale、再 XYZ 欧拉旋转、最后平移；放到 `scene` 里与 CAD 实体组合 |
| `(import-glb "examples/assets/robot.glb" :name "robot-glb" :split true ...)` | 导入 glTF 2.0 GLB；支持节点层级、TRS/matrix、Y-up→Z-up、baseColorFactor 逐顶点颜色（`:color` 可覆盖）；`:split true` 按节点返回带父级路径的命名分件；忽略纹理/UV/金属度-粗糙度/骨骼/动画/压缩 |
| 网格场景 | `model.solid=false`，体积/表面积是网格近似；STEP/SVG 链接不可用；STL/OBJ/GLB 和渲染可用 |

OBJ 解析支持 `v`/`vn`/`f`，忽略材质库、UV 和对象名；缺少法线时生成平滑法线。GLB 解析支持节点层级、TRS/matrix、三角形 primitive、baseColorFactor 逐顶点颜色，`:split true` 可拆成带父级路径的平坦命名分件；忽略纹理/UV/金属度-粗糙度/骨骼/动画/压缩。当前没有 FBX、外部 glTF、骨骼/蒙皮或可编辑树形场景层级。

### ADT / 数据
| 写法 | 说明 |
|---|---|
| `(datatype Shape (Circle r) (Rect w h))` | 注册 ADT 构造器；构造器是程序级名字，字段数在构造和 match 时检查 |
| `(match expr ((Circle r) body) ((Rect w h) body) (_ fallback))` | 按运行时标签分支；`_` 必须是最后分支 |
| `(variant "tag" field ...)` / `(variant-tag v)` / `(variant-field v 0)` | 低层构造与读取变体值 |

这是运行时标签化 ADT：没有静态泛型/类型参数。

函数：
```ling
(defun fact (n)
  (if (<= n 1) 1 (* n (fact (- n 1)))))

(defun inc (x) (+ x 1))
(defun apply-twice (f x) (f (f x)))

(part "functions"
  (box [(apply-twice inc (fact 3)) 1 1]))
```
- `defun` 只能写在顶层或 part 中；参数按位置传递，不能写在 component/函数体内。
- 匿名函数 `(lambda (x) ...)` 可以定义在顶层/part/component 或函数体内，并作为函数值/闭包传入或返回；函数帧局部值在 lambda 值创建时按值捕获，嵌套 lambda 可用。
- 函数名/lambda 可以作为值传入/返回；`(apply f x ...)` 或绑定调用 `(f x ...)` 可调用函数值。
- 支持直接自递归、同一顶层/part 块内的前向引用和互递归（编译器先预声明该块的 `defun`）；递归深度上限 256。
- 函数值依赖当前编译程序，不进入跨构建节点缓存。

### 数学
`(+ - * / % ^)`、`min`、`max`、`abs`、`sqrt`、`floor`、`ceil`、`round`、`sign`、`sin`、`cos`、`tan`、`asin`、`acos`、`atan`、`atan2`、`clamp`、`lerp`、`hypot`、`dot`、`cross`；比较 `== != > >= < <=`。
- 三角函数使用**角度制**；反三角函数返回角度制。
- `+`、`-` 支持同维向量逐项运算；`*` 支持标量×向量。
- 常量：`pi`、`tau`、`e`。

---

## 4. 常见模式

**打孔**
```ling
(subtract
  (box [40 30 10])
  (move [20 15 0] (cylinder :h 30 :r 5 :center true)))
```
注意：把圆柱沿 Z 放，中心放在孔位；高度要覆盖整个料厚（`center true` 时中心在 z=0）。

**横向孔**：圆柱默认沿 Z。转到沿 Y：`(rotate [90 0 0] (cylinder ...))`；转到沿 X：`(rotate [0 90 0] (cylinder ...))`。

**阵列孔**
```ling
(pattern
  (move [14 30 3] (cylinder :h 20 :r 3 :center true))
  :count 2
  :step [52 0 0])
```

**开口盒**
```ling
(part "tray"
  (param w 100)
  (param d 70)
  (param h 30)
  (param t 2)
  (subtract
    (box [w d h])
    (move [t t t] (box [(- w (* 2 t)) (- d (* 2 t)) (+ (- h t) 2)]))))
```

**使用标准库**
```ling
(use "std")
(part "case"
  (param w 110)
  (param d 80)
  (param h 42)
  (enclosure :w w :d d :h h :wall 2.4 :floor 2.4 :radius 4))
```
标准库组件：`enclosure`、`phone-stand`、`bracket`、`cup`、`gear`。机械零件库：`(use "mech")` 后可用 `flange`、`shaft`、`bushing`、`spacer`、`washer`、`hex-nut`、`keyed-shaft`；参数可写 `:tol 0.1` 表示 ± 工程公差元数据。可通过 `ling_examples` 查看完整示例。

---

## 5. 与 AI 的协作方式（MCP）

工具：
- `ling_manual` 读取本手册
- `ling_capabilities` 列出全部操作/签名
- `ling_examples` 列出示例或取回某示例源码
- `ling_run` 构建/修改模型：提供 `source` 新建；`params` 覆盖参数；成功返回指标 + ISO 渲染图；失败返回结构化错误
- `ling_set` 在当前模型上改参数并重跑（无需重发源码）
- `ling_render` 渲染当前模型：单视图、`sheet` 四视图、`turntable` 360° 拼图；支持 `frames`、`elevation`、`azimuth`、`transparent`、`material`（product/plastic、matte、metal、chrome、rubber、glossy）、`environment`（studio/soft/dark/none）、`gradient`（背景渐变）、`shadow`（默认 true，地面投影）
- `ling_export` 导出 STL/OBJ/GLB（OCCT 内核下还支持 STEP）或工程图 SVG 到引擎 `out/` 目录

推荐循环：
1. 先调用 `ling_manual`。
2. 用 `ling_run` 写第一版（尽量简单：先主体，再打孔/特征）。
3. 看返回的**渲染图**和**指标**自检：尺寸、体积、包围盒、是否多实体。
4. 用 `ling_set` 调参数，或重发 `ling_run` 改结构。
5. 失败时读 `code`、`hint`、`snippet`，一次修一个点。
6. 成功后调用 `ling_export` 拿 STL/OBJ/GLB 路径（需要 B-rep/STEP 时让服务端以 `--kernel occt` 或 `LINGMO_KERNEL=occt` 启动）；需要多角度时用 `ling_render` 的 `sheet` 或 `turntable`；需要工程图时用 `format: "svg"`。

### 360° 与对照渲染

- `ling_render` 传 `{"turntable": true, "frames": 12, "elevation": 20}` 会返回一圈均匀环绕的 360° 拼图；`frames` 3..72。
- 参考照片不是标准视图时，用 `azimuth`（从 +X 转向 +Y）和 `elevation`（相对 XY 平面上方）指定相机；透明背景用 `transparent: true`，方便叠加；商业产品图可用 `material` 选择塑料/哑光/金属/铬/橡胶/高光材质，用 `environment` 选择环境反射预设，用 `gradient: false` 关闭背景渐变，用 `shadow: false` 关闭地面投影。

### 工程图 SVG

- CLI：`lingmo export examples\flange.ling --format svg --out out\flange-drawing.svg`
- MCP：`ling_export` 的 `format` 用 `"svg"`；HTTP：`/api/model/<id>/export?format=svg`。
- 输出 A4 横向图框、标题栏、TOP/FRONT/RIGHT 三视图、中面 SECTION A-A 剖视、投影总尺寸和参数公差表；尺寸单位 mm。
- OCCT 绘制 HLR 可见轮廓和虚线隐藏线，Manifold 只绘制可见轮廓；曲线在 SVG 中离散化；剖视是未填充剖面线的中面切面投影，仍没有 GD&T 或尺寸链，不应把它当作完整制造图。
- 命令行等价：
  ```powershell
  lingmo turntable model.ling --frames 12 --elevation 20 --out out\360.png --frames-dir out\360-frames
  lingmo render model.ling --azimuth 30 --elevation 15 --transparent --out out\ref.png
  ```
- 如果任务是“文字/参考图/照片/视频 → 产品模型 → 商业渲染 + 360° 预测”，加载技能 `product-360-reconstruct`，按其中流程执行（文字简报、抽帧/拼图、网格、尺度门禁、渲染对比、置信度报告）。

成功响应会在 `timing` 中给出 `cacheHits` / `cacheMisses` / `compileMs` / `evaluateMs`；重复构建或只改参数时，未受影响的子树会命中内容寻址缓存。

成功响应大致结构：
```json
{
  "ok": true,
  "id": "…",
  "model": {
    "name": "phone-stand",
    "color": "#f59e0b",
    "params": [{"name": "pw", "value": 78, "description": "手机宽度", "scope": "part"}],
    "metrics": {
      "volume": 106691.8,
      "surfaceArea": 12345.6,
      "size": {"x": 94, "y": 90, "z": 91},
      "triangles": 164,
      "bodies": 1,
      "genus": 0
    },
    "warnings": []
  }
}
```

---

## 6. 错误与自检

常见错误码：
- `PARSE_*`：括号/引号/单位/颜色格式问题（`PARSE_UNCLOSED`、`PARSE_UNIT` 等）
- `UNKNOWN_OPERATION` / `UNKNOWN_SYMBOL` / `UNKNOWN_PARAMETER` / `UNKNOWN_KEYWORD`：名字错了；`hint` 通常给出建议
- `TYPE_ERROR`：需要实体却给了截面/数字等
- `VALUE_RANGE`：尺寸非正、半径过大、阵列数量越界等
- `ARG_COUNT` / `DUPLICATE_ARG`：参数个数或重复
- `FUNCTION_ARITY` / `CONSTRUCTOR_ARITY` / `UNKNOWN_CONSTRUCTOR`：函数/ADT 构造器参数数量或名字错误
- `NOT_CALLABLE` / `RECURSION_LIMIT`：调用了非函数值，或函数递归超过 256 层
- `DEFUN_SCOPE` / `DEFUN_SYNTAX` / `FUNCTION_NAME` / `LAMBDA_SYNTAX`：函数/lambda 定义位置、语法或函数名冲突
- `EMPTY_MODEL`：布尔运算把模型切空了
- `ASSERTION_FAILED`：模型里的 `assert` 没通过
- `GEOMETRY_ERROR`：内核错误（检查最近构造）
- `KERNEL_UNSUPPORTED`：当前内核暂不支持该操作（例如原生截面的 2D hull，或 Manifold 的边/面筛选 fillet）
- `STEP_UNSUPPORTED`：当前内核不支持 STEP（切换到 OCCT 内核）
- `UNIT_MISMATCH`：Length/Angle 维度不匹配（编译期错误）
- `NOT_A_SOLID` / `NO_MODEL`：最后结果不是实体或没有几何
- `UNKNOWN_PARAM`：`params` 里有模型未使用的参数名；查看 `model.params` 中的可用名字

自检建议：
- 用 `assert` 检查关键约束，例如 `(assert (> wall 1) "壁厚太薄")`。
- 注意 `warnings`：尺寸超过 2000 mm、体积小于 1 mm³、或者出现多个连通体时都会提示。
- 需要看内部时，用 `(slice solid :z 0)` 得到截面，再 `extrude` 成薄片来看。
- 不要在最终模型里保留空布尔结果。

---

## 7. 约定与限制

- 颜色支持模型级 `color` 和分件级 `paint`/`scene`；分件也能指定材质 preset；但没有装配实例/多色装配树、贴图/UV 或每面材质。
- **装配配合**：`mate` 是单点/单轴刚体对齐，适合把一个零件的某个点/方向摆到目标位置；它不是装配图求解器，不能自动处理多个相互冲突的配合。
- **工程公差**：`param` 的 `:tol` 是 ± 长度元数据，会出现在结果 `params`、IR 和工程图参数表中；目前不会自动做尺寸链分析或把公差标注到具体尺寸线上。
- 几何操作已隔离在 `Kernel` trait 后面：默认构建（`occt` feature）默认使用 OCCT B-rep，可导出 STEP，并支持 `(import-step "part.step")`；用 `--kernel manifold` 切回网格 CSG。OCCT 已支持 slice（原生截面）、hull、twist/scale/div 挤出、独立 loft、独立 sweep、hole、thread、thread-rod、非均匀实体缩放、原生截面布尔、变换、倒圆/倒角、round/miter/bevel/square 偏移和 HLR project；普通截面的 2D hull 仍用 Manifold，原生截面的 2D hull 暂不支持。边/面筛选 fillet/chamfer 仅 OCCT 支持，当前支持方向、法线、最近点、ID、迭代索引和语义名称（top/bottom/front/back/left/right、x/y/z 轴别名与中文方向别名）；用户自定义命名尚未实现。
- 参数通常是数字；布尔、字符串和向量也可以。
- `use` 只能加载模型目录、`lib/` 或包根目录内的文件，防止读取任意路径。
- 段数越大，网格越细、计算越慢；预览通常用 `:seg 48`～`64`，最终导出可再提高。
- 没有内置字体/文字实体；需要文字时用 `poly` 近似或外部处理。
