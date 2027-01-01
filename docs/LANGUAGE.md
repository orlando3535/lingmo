# Ling 语言规范（Ling 2 / LingMo v0.44.0）

Ling 是一个面向 LLM 的小型建模语言。它不是通用编程语言，而是一组**可验证、可报错、可渲染、可参数化**的产品建模原语。设计目标按优先级排序：

1. **确定性**：同一份源码 + 同一组参数 → 同一个几何结果。
2. **可自纠正**：每个错误都有稳定的 `code`、中文 `message`、可执行的 `hint` 和位置。
3. **低 token 成本**：短小的 S 表达式、隐式单位、默认值。
4. **可组合**：`component` + `use` 复用产品组件；`param` 暴露可调参数。
5. **可验证**：引擎返回体积、表面积、包围盒、质心、连通体、亏格、三角面数和渲染图，AI 不靠猜。

---

## 1. 词法

- 空白、`,`：分隔符。
- 注释：`;` 或 `//` 到行尾。
- 数字：`123`、`1.5`、`.5`、`1e-3`，可带单位后缀：
  - 长度：`mm`、`cm`、`m`、`um`、`in`、`ft`
  - 角度：`deg`、`rad`
  - 带单位的值在解析时统一换算为 mm / 度；**无单位数字不作为固定默认长度**，而是按上下文推断（无约束时按无量纲处理）。显式单位始终保留并参与维度检查。
- 字符串：`"..."` 或 `'...'`，支持 `\n`、`\t`、`\\`、`\"`、`\uXXXX` 等转义。
- 布尔：`true` / `false`。
- 颜色字面量：`#RGB` 或 `#RRGGBB`（解析为字符串值）。
- 符号：除分隔符外的连续字符，例如 `box`、`phone-stand`、`hole-d`、`+`、`>`。
- 关键字：`:` 加名称，例如 `:center`、`:r`、`:seg`。

## 2. 语法

```text
program   := form*
form      := atom | list | vector
list      := '(' form* ')'
vector    := '[' form* ']'
atom      := number | string | symbol | keyword | bool
```

调用形式是 `(操作 参数...)`，命名参数是 `:key value`。关键字不能当作值使用。

## 3. 编译与求值模型

Ling 2 是**编译型功能图语言**：源码先编译为惰性、内容寻址的 DAG（`docs/ENGINE.md`），再编译为字节码由 VM 执行，只求值根节点与断言可达的部分。

- 编译期：解析、符号解析、组件内联、`use` 加载、参数覆盖、`datatype` 构造器注册与 `match` 模式检查、未知操作/未知符号检查、组件递归检查、**几何种类推断与检查**（实体/截面/数字/向量等）、**Length/Angle 维度推断**（`UNIT_MISMATCH`）。
- 求值期：节点惰性求值、`if` 只开路的分支、断言按 `Seq` 顺序执行、几何操作调用 builtins。
- **死代码消除**：块内非最后的、未被引用的表达式不进入求值路径；`define` 只在被使用时求值。
- `assert` 是有序副作用；它会被串进它所在块的返回值之前。
- 节点有结构 hash；相同结构的节点在跨构建/跨会话时复用缓存结果（`timing.cacheHits`）。

每个 `part` / `component` / 顶层块按顺序处理“语句”：

```ling
(param 名称 默认值 ["描述"] [:tol ±长度])    ; 定义可调参数；:tol 输出 ± 工程公差元数据
(define 名称 表达式)            ; 定义局部变量
(component 名称 ...)            ; 定义组件
(datatype 类型名 (构造器 字段...) ...) ; 注册 ADT 构造器（程序级）
(defun 名称 (参数...) 函数体...)       ; 顶层/part 函数；支持递归和函数值
(use "路径")                    ; 编译期加载库；路径必须是字符串字面量
(color 颜色)                     ; 设置模型级颜色
(paint 颜色 实体 [:material "metal"]) ; 给分件设置渲染颜色和可选材质（不改变几何）
(scene (paint 颜色 实体) ...)      ; 多材质分件场景
(assert 条件 ["说明"])           ; 自检
```

其它形式都作为表达式求值；块内**最后一个表达式的值**是该块的返回值（`part` 要求它必须是 Solid）。语句本身不参与返回值。

- `if` 是表达式：`(if 条件 真分支 [假分支])`。只求值命中的分支。
- 真值：`false`、`0`、空字符串、`null` 为假；其余为真。
- 作用域：词法作用域。`component` 捕获定义环境；调用时创建子环境。
- 名称可以重定义；后定义覆盖先定义。
- 顶层 `param` 和 `part` 内 `param` 会记录到结果 `model.params`；组件调用时在**模型作用域**（root 或 part）传入/省略的参数也可能被 `params` 覆盖机制影响。

### 3.1 参数覆盖

API / CLI / MCP 的 `params` 会覆盖：
- 顶层和 `part` 内的 `param`（按名称）；
- 在 root/part 作用域直接调用组件时、未显式传值的组件参数（按名称）。

若 `params` 中的名字没有被任何 `param` 使用，构建返回 `UNKNOWN_PARAM`，并在 `hint` 中列出可用名称。这样 AI 不会静默忽略拼错的参数。

### 3.2 组件

```ling
(component bracket
  (param w 80 "宽度")
  (param t 6 "板厚")
  ...
  (box [w 60 t]))

(part "b"
  (bracket :w 100 :t 8))
```

- 调用参数：关键字优先；位置参数按 `param` 定义顺序绑定。
- 未传的参数使用默认值；默认值表达式可以引用前面已绑定的参数。
- 未知参数 → `UNKNOWN_PARAMETER`；重复赋值 → `DUPLICATE_ARG`。
- 组件调用在编译期内联到功能图；**递归组件**会被拒绝（`RECURSION_UNSUPPORTED`）。递归函数改用顶层/part `defun`（见 3.2.2），函数值通过当前程序的函数表执行。

### 3.2.1 ADT 变体与 match

```ling
(datatype Shape
  (Circle r)
  (Rect w h))

(part "plate"
  (define shape (Rect 80 30))
  (match shape
    ((Circle r) (cylinder :h 5 :r r))
    ((Rect w h) (box [w h 5]))
    (_ (box [1 1 1]))))
```

- `datatype` 注册构造器名及其字段数；构造器是**程序级**的，名字不能与内置操作、参数、变量或组件重名。
- 构造器调用 `(Circle 10)` / `(Rect 80 30)` 产生带标签的值。值在运行时以带字符串标签的向量表示；`variant`、`variant-tag`、`variant-field` 可显式访问。
- `match` 按构造器标签选择分支；分支模式写成 `((构造器 字段名...) 结果表达式)`，字段名只绑定该分支的字段。`_` 分支是通配符，必须放在最后。
- 模式支持任意字段数，但不支持嵌套模式；未命中且无通配符时返回 `null`。
- 这是**运行时标签化 ADT**：目前没有静态类型参数化/泛型，泛型仍属于后续语言层工作。

### 3.2.2 函数、递归与一等函数值

```ling
(defun fact (n)
  (if (<= n 1) 1 (* n (fact (- n 1)))))

(defun inc (x) (+ x 1))
(defun apply-twice (f x) (f (f x)))

(part "functions"
  (box [(apply-twice inc (fact 3)) 1 1]))
```

- `defun` 只能写在顶层或 `part` 的语句区；不能写在 component 或函数体内。
- 参数只按位置传递，不支持关键字参数；参数数量在编译期检查。函数体最后一个表达式是返回值，可以包含 `define`/`assert`。
- 可以写匿名函数：`(define f (lambda (x) (* x 2)))`，然后 `(f 5)` 或 `(apply f 5)`。`lambda` 可以定义在顶层、part、component，或另一个函数/lambda 内。
- 函数名和 lambda 都可以当作值使用：可以传给参数、装进向量/变体、作为返回值，也可通过 `(apply f x ...)` 或绑定名 `(f x ...)` 调用。
- 直接调用 `(fact 5)` 在编译期解析到函数 ID；绑定变量调用 `(f 5)` 在运行期检查值和参数数量。
- 函数体可以读取定义时可见的变量：顶层/part 绑定通过节点引用捕获，保持惰性；函数帧内的局部绑定（参数、局部 `define`、内联 component 的参数）由闭包按值捕获。
- 闭包只捕获 lambda 函数体实际用到的帧局部槽；未使用的槽不进入闭包值。捕获在 lambda 值创建时发生，因此函数局部值会在闭包创建时求值。
- 支持直接自递归、同一顶层/part 块内的前向引用和互递归：编译器在进入块时先扫描并注册该块所有 `defun`，再编译表达式/函数体。
- 函数调用有 256 层递归深度上限，超出返回 `RECURSION_LIMIT`。
- 函数值/闭包依赖当前编译程序中的函数表；含函数值/闭包/函数调用的节点不会进入跨构建节点缓存。
- 函数值和闭包不能序列化到参数/文件。

### 3.2.3 分件颜色与 scene

```ling
(part "two-tone"
  (scene
    (paint "#4b5563" (box [80 50 20]))
    (paint "#fb923c" (move [25 15 20] (box [30 20 5])))))
```

- `(paint 颜色 实体 [:material 材质])` 返回带渲染颜色和可选材质的分件；颜色用 `#RGB`/`#RRGGBB` 或常用颜色名，不改变几何。
- `(scene (paint 颜色 实体) ...)` 把多个分件组合成多材质场景；最终结果可以是 `scene` 或单个 `paint`。
- 渲染时每个分件的颜色写入顶点色（见 `mesh.colors`），材质 preset 写入 `mesh.materials`/`mesh.material_palette`；最终 `model.parts` 列出分件颜色和材质；`metrics`、体积、STEP 使用分件并集。
- 未指定 `:material` 的分件使用渲染器全局的 `--material`/`material`；没有贴图/UV 或每面材质。
- `paint`/`scene` 不能用于布尔/变换等几何操作；它们是顶层渲染分组，不是新几何类型。

### 3.3 use 与路径

- `(use "std")` 加载内置 `lib/std.ling`；`(use "mech")` 加载 `lib/mech.ling` 机械零件库；路径必须是字符串字面量（编译期库加载）。
- 相对路径相对于当前文件；裸名称先查找 `lib/<name>.ling`，再查找模型目录 / 包目录。
- 内置组件：`std` 提供 `enclosure`、`phone-stand`、`bracket`、`cup`、`gear`；`mech` 提供 `flange`、`shaft`、`bushing`、`spacer`、`washer`、`hex-nut`、`keyed-shaft`。
- 只能读取允许的根目录：包根、模型目录、模块目录；越界返回 `LOAD_FORBIDDEN`。
- 循环引用返回 `USE_CYCLE`。
- 单文件上限 2 MB；依赖文件数上限 64。

---

## 4. 坐标与放置约定

- 长度单位 mm；角单位度；Z 向上；右手系。
- 静态维度系统：`mm/cm/m/um/in/ft` 是长度，`deg/rad` 是角度，`seg/count/scale` 等是无量纲；几何操作、旋转/扭转/三角函数等分别在编译期校验。`+`/`-`/比较要求同维度，`*`/`/` 用指数代数；无单位数字/参数由使用处推断。
- `box [x y z]` / `square [w h]` 默认从原点向正方向展开；`:center true` 居中。
- `cylinder` / `cone` 底面在 z=0，圆心在 XY 原点；`:center true` 时沿 Z 居中。
- `sphere` 以原点为中心。
- `torus` 在 XY 平面，绕 Z 轴。
- `extrude` 沿 +Z；`center true` 时上下居中。
- `revolve` 绕 Y 轴旋转，输出以 Z 为高度轴：截面 x 是半径，y 是高度；轮廓必须在 x ≥ 0 一侧。
- `loft` 依次用 `:z` 中的高度放置截面；截面先按二维坐标放在 z=0，再平移到各自高度。当前只支持单轮廓截面，带孔或多轮廓会报 `KERNEL_UNSUPPORTED`。
- `sweep` 的二维截面先把法线对齐到路径首段切线，再平移到路径起点；`:path` 是三维折线，不能包含连续重复点。当前只支持单轮廓截面。`:frame` 为 `"fixed"`（默认，不旋转截面）、`"torsion"`（随曲率旋转）或 `"up"`（保持 `:up` 方向）。
- `hole` 的 `:at` 是开口表面上的点，`:axis` 是指向实体外的表面法线；孔沿 `-axis` 进入材料。`:through true` 会按实体包围盒自动贯穿；盲孔使用 `:depth`；`:cbore [半径 深度]` 在开口处增加圆柱沉孔，`:csink [开口半径 深度]` 增加锥形沉孔；两者不能同时使用。
- `thread` 创建简化三角牙型的内螺纹孔：先切大径孔，再沿螺旋线并合三角牙型脊。`:r` 是大径，`:pitch` 是螺距，`:tooth` 是牙高（默认 `0.6 × pitch`）；`:at`/`:axis`/`:depth`/`:through` 与 `hole` 同义。它不是带公差的 ISO 认证螺纹；目前仅 OCCT 内核支持。
- `thread-rod` 创建简化三角牙型的外螺纹圆杆：从小径圆柱开始，沿螺旋线并合向外牙型脊，再裁到 `:length` 和 `:r` 的范围。`:r` 是大径，`:length` 是杆长，`:pitch` 是螺距，`:tooth` 是牙高（默认 `0.6 × pitch`），`:at` 是起点中心，`:axis` 是杆轴向；仅 OCCT 内核支持。
- `mirror` 的向量是平面法线，镜像平面过原点。
- `pattern` 的 `:step` 是相邻副本的平移；`ring` 的副本中心位于半径 `:radius` 的圆上，角度均分，默认 360°。

---

## 5. 内置操作

### 实体 / 截面
- `(box [x y z] :center false)`（别名 `cube`）
- `(square [w h] :center false)`
- `(cylinder h r :r2 r :seg 64 :center false)`，也可 `(cylinder h r r2)`
- `(cone h r1 r2 :seg 64 :center false)`
- `(sphere r :seg 64)`
- `(torus :r 20 :r2 4 :seg 64)`
- `(circle r :seg 64)`
- `(poly [[x y] ...])`（别名 `polygon`）
- `(extrude profile :h 10 :twist 0 :scale 1 :center false :div 0)` — OCCT 下支持 `:twist/:scale/:div`，用多截面 loft 构造 B-rep；`:scale [sx sy]` 对圆会离散为多边形，均匀缩放圆保持解析圆
- `(revolve profile :angle 360 :seg 64)`
- `(loft sec0 sec1 ... :z [z0 z1 ...] :ruled false)` — 至少 2 个单轮廓截面；`OCCT` 下构造 B-rep 放样实体
- `(sweep profile :path [[x y z] ...] :frame "fixed" :up [0 0 1])` — 沿 3D 折线扫掠单轮廓截面；`OCCT` 下构造 B-rep 实体
- `(hole solid :r 3 :depth 10 :at [x y z] :axis [0 0 1] :through false :cbore [r depth] :csink [r depth])` — 钻孔特征，支持盲孔、通孔、圆柱沉孔（`:cbore`）与锥形沉孔（`:csink`）；OCCT 和 Manifold 均可用
- `(thread solid :r 3 :pitch 1.5 :depth 10 :at [x y z] :axis [0 0 1] :through false :tooth 0.9)` — 简化内螺纹孔特征；仅 OCCT 内核可用
- `(thread-rod :r 5 :length 20 :pitch 1.5 :tooth 0.9 :at [0 0 0] :axis [0 0 1])` — 简化外螺纹圆杆；仅 OCCT 内核可用

### 布尔 / 阵列 / 检查
- `(union a b ...)`（实体或截面；OCCT 截面布尔为原生路径）
- `(subtract a b ...)`（别名 `difference`、`cut`）
- `(intersect a b ...)`（别名 `intersection`）
- `(hull a b ...)` — OCCT 下从网格顶点算凸包并缝合成平面多面体 B-rep；多面体输入精确，曲面输入跟随三角化
- `(edge-ids solid)` / `(face-ids solid)` — 返回当前构建中 OCCT 边/面的 TShape ID 向量；ID 仅在同一个构建内有效，不跨进程/重建稳定
- `(fillet ... :edge-id ids)` / `(chamfer ... :face-index 0)` — 用 ID 或索引选择任意边/面；一次只能给出一个选择器
- `(slice solid :z 0)` — 水平截面；OCCT 返回原生 Face（含孔），可继续 extrude/revolve
- `(project solid)` — 沿 Z 向 XY 平面投影；OCCT 返回 HLR 可见轮廓构成的原生截面，可继续 extrude/revolve/布尔
- `(pattern geometry :count 3 :step [20 0 0])`
- `(ring geometry :count 6 :radius 20 :angle 360)`

### 变换
- `(move [dx dy dz] geometry)`（参数顺序可交换）
- `(rotate [rx ry rz] geometry)`（截面传角度）
- `(scale s geometry)`（s 为正数或向量；OCCT 下非均匀向量缩放可用，曲面结果由 OCCT GTransform 近似）
- `(mirror [nx ny nz] geometry)`
- `(mate solid :from [x y z] :axis [0 0 1] :to [x y z] :to-axis [0 0 1] :roll 0 :flip false)` — 单点/单轴装配配合约束：把 `solid` 上的源点/源轴刚体对齐到目标点/目标轴；`:roll` 绕目标轴旋转，`:flip` 反向目标轴（用于两个面法线相对）。返回变换后的实体。

### 圆角 / 倒角 / 壳 / 偏移
- `(fillet geometry :r 2 :seg 24)` — 全边倒圆；OCCT 下可加 `:edge-axis [0 0 1]`（选平行边）、`:face-normal [0 0 1]`（选外法线方向的面）、`:edge-name "top"` / `:face-name "top"`（语义名称：top/bottom/front/back/left/right、x+/x-/y+/y-/z+/z-；边还可用 x/y/z/vertical；面名称也支持中文上面/底面/前面/后面/左面/右面）、`:edge-point [x y z]` / `:face-point [x y z]`（选最近边/面）、`:edge-id` / `:face-id`（用 `edge-ids` / `face-ids` 返回的句柄）或 `:edge-index` / `:face-index`（从 0 开始的迭代索引）选择边/面，再倒其边
- `(chamfer geometry :c 1)` — 全边倒角；同样支持上述全部选择器
- `(shell solid :t 2 :seg 24)` — 封闭抽壳
- `(offset section :d 2 :join "round" :seg 32 :miter 2)` — 仅截面；OCCT 下 round/miter/bevel/square 都为原生路径（round=Arc、miter=Intersection，bevel/square 在 miter 面上 2D 倒角；`:seg`/`:miter` 不生效）。BRepFillet2d 只处理直线和圆弧边界，含 B-spline 边界的原生 bevel/square 可能失败。

默认 OCCT 内核下，这些操作是 B-rep 全边精确 fillet/chamfer 与 shell；切到 Manifold（`--kernel manifold`）时变为形态学 Minkowski 和/差，对复杂形状可能较慢且只处理凸边/凸角。带选择器的调用在 Manifold 下返回 `KERNEL_UNSUPPORTED`。半径/壁厚过大会返回 `VALUE_RANGE` 或 `KERNEL_UNSUPPORTED`。`shell` 没有开口；开口容器用布尔差集或标准库 `enclosure`。

### 网格资产 / CG

- `(import-obj "model.obj" :name "hero" :color "#60a5fa" :material "glossy" :translate [0 0 0] :rotate [0 0 0] :scale 1)` 导入 Wavefront OBJ 网格，返回可放入 `scene` 的分件（`geometry = "mesh"`）。
- `(import-glb "model.glb" ...)` 导入 glTF 2.0 二进制 GLB：支持三角形 POSITION/NORMAL/索引、节点层级、TRS 或 matrix 节点变换、Y-up→Z-up 转换，以及每个 primitive 的 `pbrMetallicRoughness.baseColorFactor` → 逐顶点颜色；显式 `:color` 会覆盖材质色。纹理、UV、金属度/粗糙度、骨骼、动画、morph target 和 Draco/meshopt 压缩仍被忽略。
- `import-glb` 的 `:split true` 会按节点返回带父级路径的命名分件（如 `robot/head`、`robot/torso`），返回值是 `scene`；可以放进外层 `scene`，外层会把拆分场景展开为平坦分件列表。当前不保留可编辑的树形层级。
- 路径相对进程工作目录；找不到时再尝试包根目录（例如 `examples/assets/robot.obj`）。
- 变换顺序：先 scale（单个数或 `[sx sy sz]`），再按 XYZ 欧拉角旋转（角度制），最后 translate。`scale` 必须为正。
- OBJ 解析支持 `v`、`vn`、`f`（三角面/多边形会扇形三角化），忽略 `vt`、材质库、对象/组名；缺少法线时按顶点累积计算平滑法线。
- 含网格资产的场景：`model.solid=false`，体积/表面积是网格近似，STEP/工程图 SVG 链接不可用；STL/OBJ/GLB 导出和渲染可用。
- 当前支持 OBJ 与 GLB（GLB 可读取节点层级/TRS，并可用 `:split true` 拆成平坦命名分件，读取 baseColorFactor 逐顶点颜色），但没有 FBX、外部 glTF、可编辑树形场景层级、纹理/UV、PBR 金属度/粗糙度、骨骼/蒙皮或节点材质；`import-obj`/`import-glb` 是 CG 资产入口，不是从零角色建模器。

### STEP / B-rep 内核
- `(import-step "part.step")`（别名 `(step "part.step")`）读取 STEP 实体并返回一个实体；需要 `--kernel occt` 或 `LINGMO_KERNEL=occt`。相对路径相对于进程工作目录。
- 不在语言内导出；通过 `lingmo export --format step`、HTTP `/api/model/<id>/export?format=step` 或 MCP `ling_export` 输出 STEP。
- GLB 导出：`lingmo export --format glb`、HTTP `format=glb` 或 MCP `ling_export`；输出带法线和逐顶点颜色的 glTF 2.0 二进制，坐标写 mm 并转换 Z-up→Y-up；不导出材质 preset、UV 或骨骼。
- 工程图导出：`lingmo export --format svg`、HTTP `format=svg` 或 MCP `ling_export` 的 `"svg"`。输出 A4 横向 TOP/FRONT/RIGHT 三视图、总体尺寸和参数 `:tol` 表；OCCT 同时输出虚线隐藏线，Manifold 只输出可见轮廓；曲线在 SVG 中离散化，不含剖视或 GD&T。
- OCCT 的 `slice` 已支持：返回原生 Face 截面（包含孔），可继续 `extrude`/`revolve`；`union`/`subtract`/`intersect`、`translate`/`rotate`/`scale`/`mirror`、`fillet`/`chamfer`、`offset :join "round"|"miter"|"bevel"|"square"` 也走原生 OCCT 路径；`project` 已由 OCCT HLR 提取可见轮廓并返回原生截面；独立 `loft` 与 `sweep` 支持多截面/路径放样扫掠（当前限单轮廓）；`hole` 支持盲孔、通孔与圆柱/锥形沉孔；`thread` 提供简化三角牙型内螺纹孔；`thread-rod` 提供简化外螺纹圆杆。2D `hull` 暂不支持；普通截面的 2D hull 仍用 Manifold。非均匀实体缩放已支持（OCCT `BRepBuilderAPI_GTransform`，曲面为 B-spline 近似）；按边/面选择支持方向、法线、最近点、ID、迭代索引和语义名称（top/bottom/front/back/left/right、x/y/z 轴别名，以及中文上面/底面/前面/后面/左面/右面）；用户自定义命名尚未支持。

### 分件颜色 / scene
- `(paint 颜色 实体 [:material 材质])` — 给分件设置渲染颜色和可选材质
- `(scene (paint 颜色 实体) ...)` — 多材质分件场景；渲染使用各分件颜色/材质，metrics/STEP 使用并集

### ADT / 数据
- `(variant "tag" field ...)` — 低层构造带标签的变体值；`datatype` 构造器调用会生成同样的值
- `(variant-tag value)` — 读取标签字符串
- `(variant-field value index)` — 读取从 0 开始的字段

### 函数
- `(f arg ...)` — 直接调用函数 `f`（函数名在顶层/part 中由 `defun` 定义）
- `(apply f arg ...)` — 调用一个函数值表达式；`f` 可以来自 `define`、参数、变体字段或返回函数的函数
- `(lambda (参数...) 函数体...)` — 匿名函数值；可定义在顶层/part/component 或函数内，函数帧局部值按值捕获
- 函数名和 lambda 值都可传入/返回；函数体/参数只支持位置参数

### 数学
- 算术：`+ - * / % ^ pow`
- 取值：`min max abs sqrt floor ceil round sign clamp lerp hypot`
- 三角：`sin cos tan asin acos atan atan2`（角度制）
- 向量：`dot cross`
- 比较：`== != > >= < <=`
- 常量：`pi tau e`

`+`/`-` 对同维向量逐项运算；`*` 支持标量 × 向量；`/` 支持向量 ÷ 标量。`==`/`!=` 支持数字、布尔、字符串和向量；几何体不能直接比较。

---

## 6. 结果与错误

成功：

```json
{
  "ok": true,
  "id": "16 位十六进制",
  "geometryHash": "16 位十六进制",
  "model": {
    "name": "phone-stand",
    "color": "#f59e0b",
    "params": [{"name": "pw", "value": 78, "description": "手机宽度", "scope": "part"}],
    "metrics": {
      "volume": 0.0, "surfaceArea": 0.0,
      "boundingBox": {"min": [0,0,0], "max": [0,0,0]},
      "size": {"x": 0, "y": 0, "z": 0},
      "center": [0,0,0], "centroid": [0,0,0],
      "triangles": 0, "vertices": 0, "bodies": 1, "genus": 0,
      "units": {"length": "mm", "area": "mm^2", "volume": "mm^3"}
    },
    "dependencies": [],
    "warnings": []
  },
  "source": "...",
  "file": null,
  "kernel": "manifold3d 4.0.0",
  "irVersion": 2,
  "timing": {"compileMs": 0.2, "evaluateMs": 1.0, "extractMs": 1.0, "cacheHits": 0, "cacheMisses": 12, "evaluatedNodes": 12}
}
```

失败：

```json
{
  "ok": false,
  "errors": [{
    "code": "UNKNOWN_OPERATION",
    "message": "未知操作 'boxx'。",
    "hint": "你是不是想用 'box'？",
    "phase": "eval",
    "file": "<inline>",
    "line": 3, "col": 10,
    "snippet": "> 3 |   (boxx [10 20 30])"
  }],
  "source": "...",
  "file": null
}
```

- `phase`：`parse` / `eval`。
- 错误码前缀 `PARSE_*` 表示读取阶段失败。
- 警告 `warnings` 包括：尺寸 > 2000 mm（单位检查）、体积 < 1 mm³、多个不连通实体。

---

## 7. 失败自纠正建议

1. 先看 `code` 和 `hint`，不要逐字阅读长文本。
2. 看 `snippet` 的 `>` 行，定位到具体括号/操作。
3. `TYPE_ERROR` 通常意味着把二维截面当三维用（记得 `extrude`/`revolve`）。
4. `EMPTY_MODEL` 通常是差集把实体全切掉了，或尺寸为零/负数。
5. `VALUE_RANGE` 通常是半径/阵列/尺寸越界；改到合理范围。
6. `UNKNOWN_PARAM` 时看 `model.params` 或 `hint` 中的参数名。

---

## 8. 限制与路线图

当前版本（Rust + Manifold 三角网格内核）：
- 输出可制造性：STL/OBJ/GLB/工程图 SVG；使用 OCCT 内核（`--kernel occt` / `LINGMO_KERNEL=occt`）时可导出 STEP B-rep，并可用 `(import-step "part.step")` 导入。
- 支持 `paint`/`scene` 分件颜色和分件材质 preset，并可用 `import-obj`/`import-glb` 导入 OBJ/GLB 网格资产；但没有装配实例/多色装配树、FBX、贴图/UV 或每面材质。
- 无文字实体、无草图约束求解；装配层只有单点/单轴 `mate` 刚体对齐，没有装配图、零件实例引用和多约束求解器。
- 参数 `:tol` 是 ± 长度元数据，写入 IR/模型 `params` 并在工程图参数表中展示；还不参与尺寸链分析或自动尺寸标注。
- 精度为网格近似；圆/球用分段近似。
- 不支持读取任意路径的库。

路线图：B-rep / STEP 后端（Kernel ABI 已落地）、字节码执行后端（已落地）、泛型/静态 ADT 类型系统、装配体与多色、草图约束、工程图（已有带隐藏线的三视图）与标注、MCP 会话持久化、更多标准组件。
