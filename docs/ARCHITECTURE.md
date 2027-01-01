# LingMo 架构

## 1. 目标

LingMo 的核心不是“让 AI 操作 CAD 界面”，而是把建模改造成一个对 AI 友好的**函数调用循环**：

```text
源码 + 参数
   ↓ 解析 / 求值
实体 / 截面（Manifold）
   ↓ 网格化 + 质量检查
指标 + 网格 + 错误/警告
   ↓ 渲染
PNG（给 AI 看）+ 结构化 JSON（给 AI 读）
   ↓ AI 修改源码或参数
重复，直到满足要求
```

因此每个模块都围绕三件事：**确定性**、**可检查**、**可恢复**。

---

## 2. 技术选型

### 为什么是 Rust

- 单二进制分发：CLI、HTTP 服务、MCP 服务共用一个可执行文件。
- 内存安全 + 强类型：解析器/求值器/服务端没有 GC 停顿，错误处理用 `Result` 显式传播。
- 与 C++ 几何内核的边界可控：`manifold3d` 提供安全 Rust 包装，`Manifold` / `CrossSection` 自动 `Drop`、实现了 `Send + Sync`。
- 未来可编到 WASM，把引擎直接放进浏览器/边缘运行（尚未启用）。

### 为什么是 Manifold

- 对三角网格做布尔时，Manifold 的目标是**保证结果仍是流形**，这对自动化建模至关重要——AI 不需要处理破损网格。
- 支持 f64、2D 截面、挤出/旋转、Minkowski 和/差、凸包、分解、法线计算。
- 已有官方 Rust 绑定（`manifold3d` 0.5.1 封装 Manifold 4.0.0）。
- 许可 Apache-2.0。

Manifold 负责快速网格 CSG；OCCT/B-rep 后端（0.4）通过 Kernel ABI 提供精确 B-rep、全边 fillet/chamfer 与 STEP。两个后端共享同一语言、编译器、IR 和缓存层。

### 为什么渲染器自己写

- 构建循环里需要**无头**（headless）PNG，不能依赖浏览器或 GPU。
- 输出要确定、可重复；软件光栅化只需标准库 + `png`。
- 支持特征边、超采样、四视图拼图；实现约 600 行 Rust。

引擎是 headless 的：渲染只产出 PNG，不依赖浏览器；任何交互界面都是独立的可选客户端，不属于引擎核心。

---

## 3. 模块

### `parser.rs`
- 词法：空白、`,`、`;`/`//` 注释、字符串转义、数字+单位、`#RRGGBB`、`:keyword`。
- 语法：S 表达式 + 向量 `[...]`。
- 每个 AST 节点带 `Loc { file, line, col }`；读到未闭合括号时报告**左括号位置**。
- 数值单位在读取时归一化（长度 → mm，角度 → 度），避免下游单位混乱。

### `value.rs`
```rust
enum Value {
  Number(f64), Bool(bool), Str(String), Vector(Vec<Value>),
  Solid(SolidShape), Section(SectionShape), Null
}
```
- 几何用内核不透明句柄共享（内部是 `Arc`），布尔/变换产生新值，不复制顶点。
- `Value` 不包含解释器专用类型（组件、环境），因此是 `Send + Sync`。
- `Value::to_json()` 用于参数和结果展示；`Geometry` 序列化为占位字符串。

### `compiler.rs`
- 把 AST 编译为 `Program`；作用域快照/闭包、组件内联、参数覆盖都在这里完成。
- 编译期完成符号解析、组件参数校验、重复关键字、`use` 路径、组件递归检查，`datatype` 构造器注册、`match` 分支/字段/arity 检查，以及块内 `defun` 预声明、`defun`/`lambda` 函数表注册、参数/arity、函数名冲突与闭包捕获槽分配。
- 组件默认值按顺序在子作用域中编译；组件调用处生成 Function body 的节点图。
- `if` → `Select`；`assert` → `Assert` + `Seq` 效果链。
- `param`/`define`/`component`/`use`/`color` 是编译期结构或元数据，不产生运行时指令。

### `ir.rs`
- `NodeKind`：Const / Vector / Op / Select / Assert / Seq。
- 每个节点有源码 `Loc` 和结构 hash（SHA-256 前 128 位）。
- `Program` 保存节点、根节点、参数绑定、组件调用绑定、颜色节点、依赖与已应用覆盖。
- `Program::to_json()` 供 `lingmo ir` 检查编译产物。

### `evaluator.rs`
- `NodeCache`：内容寻址 LRU（8192 节点）；namespace 含语言/IR/kernel 版本。
- `GraphEvaluator`：树遍历求值器，局部 memo + 全局节点缓存，保留作对照/回归测试。
- `BytecodeEvaluator`：把每个功能图节点编译成指令块，用调用帧执行；同样带局部 memo + 全局节点缓存，是默认求值路径。
- `Const`/`Vector`/`Op`/`Select`/`Assert`/`Seq` 的语义见 `docs/ENGINE.md`。
- 几何值 `Arc` 共享，缓存可在 HTTP 线程与 MCP 会话间复用。

### `model.rs`
- `Engine { cache: Arc<NodeCache> }`；`Engine::build()` 是完整构建入口。
- `build_model()` 是进程级全局引擎的兼容入口。
- 错误都收敛为 `LingError { code, message, hint, loc, phase, details }`；`snippet` 在模型层补上。

### `dimension.rs`
- 在 IR 上运行 Length/Angle 维度推断，结果写回 `Node.dim`。
- 显式单位后缀保留维度；无单位数字/参数按上下文推断；`UNIT_MISMATCH` 为编译期错误。
- 支持指数代数（`L^2`、`L·A^-1`）、向量元素统一维度，以及几何/角度/无量纲参数约束。

### `kernel.rs`
- `Kernel` trait 定义全部高层几何操作、度量、网格化与 STEP I/O；`SolidShape`/`SectionShape` 是不透明句柄。
- `ManifoldKernel` 实现网格 CSG、Minkowski 倒圆/倒角/抽壳、截面偏移、布尔、变换、切片、投影。
- 这是唯一直接调用 `manifold3d` 的引擎模块。

### `occt.rs`
- `OcctKernel` 通过 vendored cadrum 调用 OpenCASCADE 8.0.2；B-rep 实体、布尔、刚体变换、多截面 loft 挤出与独立 `loft`、凸包、全边及按方向/法线/最近点选择的倒圆倒角、抽壳、度量、网格和 STEP 读写。
- 使用 `Mutex`/全局 OCCT 锁保护非 `Sync` 的 OCCT 句柄；支持多实体 compound 结果（阵列、环阵）。
- v0.39 通过 vendored cadrum 支持非均匀实体缩放（GTransform，曲面为 B-spline 近似）、原生 `slice`（半空间截取真实 Face）、原生截面布尔（临时棱柱 → 3D 布尔 → 重新切片）、变换/倒圆/倒角、round/miter/bevel/square 偏移（bevel/square 用 `BRepFilletAPI_MakeFillet2d`）、基于 OCCT HLR 的 `project`（轮廓投影）、独立 `loft`/`sweep`（限单轮廓截面）、`hole`/`thread`/`thread-rod` 机械特征（含 `:csink`）以及按 ID/索引/语义名称的边面选择；执行层有字节码 VM；跨内核的单点/单轴 `mate` 装配对齐原语；参数 `:tol` 公差元数据；`lib/mech.ling` 机械零件库（含 `hex-nut`/`keyed-shaft`）；`drawing.rs` 基于 HLR 可见/隐藏轮廓生成三视图 SVG 工程图，并对中面进行半空间切除后投影出 `SECTION A-A` 剖视；无头渲染加入三点棚拍光照、程序化环境反射、材质预设与屏幕空间地面投影（vendored `hlr_paths`/`hlr_hidden_paths` 支持开放轮廓，不要求闭合线框）；语言层有运行时标签化 ADT（`datatype` 构造器、`match`、`variant-*`）和顶层一等函数值/匿名 `lambda`/闭包/直接递归/块内互递归（`defun`/`lambda`/`apply`/`FunctionRef`/`Closure`/`Call`/`Apply`/`Param`）。2D hull 仍未实现，仍用 Manifold；`hull`/非均匀缩放的精度边界见 README。

### `builtins.rs`
- `BUILTINS: &[BuiltinDef]` 表提供名称、签名、描述、别名；同一张表生成 `/api/capabilities` 和 MCP `ling_capabilities`。
- 参数解析统一用 `Args { pos, kw }`，每个操作显式校验未知关键字和位置参数数量。
- 几何操作全部交给 `kernel: &dyn Kernel`；builtins 只做参数校验、结果包装和数学运算。
- `pattern`/`ring` 用内核的平移/旋转/并集组合；`fillet`/`chamfer`/`shell`/`offset` 直接调用内核的高层特征方法。

### `model.rs`
构建管线：

1. 解析根文件，得到 AST。
2. 编译为 `Program` 功能图（编译期符号解析、组件内联、参数绑定）。
3. 用 `BytecodeEvaluator` + `NodeCache` 求值颜色与根节点，取得最终 `SolidShape`；度量、包围盒、网格化全部通过 `Kernel`。
4. 检查：
   - 最终值必须是 Solid；
   - 所有 API 参数覆盖都被使用，否则 `UNKNOWN_PARAM`；
   - `solid.status()` 必须是 `NoError`；
   - `solid.is_empty()` 必须为 false；
   - 网格必须非空。
5. 指标：
   - `volume`、`surface_area`、`bounding_box`、`genus`、`decompose().len()`
   - 质心用四面体体积加权从网格计算
   - 三角面/顶点数来自 `to_mesh_f64()`
6. 哈希：
   - `id` = SHA-256(`"lingmo-v0.50.0"` + source + 排序参数 + 根文件 + 依赖哈希 + 颜色 + 分件变换) 前 16 位
   - `geometryHash` = 将顶点按 0.0001mm 取整后与索引一起哈希
7. 错误补全：
   - 根据 `loc.file` 选择根源码或库源码，生成 `snippet`；
   - 保留 `phase`、`code`、`hint`、`line/col`。

结果中 `params` 优先使用显式 `part`/顶层参数；若没有，则使用最近一次 root 级组件调用的绑定参数。这样 `(use "std") (gear ...)` 也能直接通过 `ling_set` 调参。

### `loader.rs`
- `find_package_root()`：依次查 `LINGMO_HOME`、可执行文件及祖先目录、当前目录、`CARGO_MANIFEST_DIR`。
- 裸名先在 `lib/<name>.ling` 找（`std`）。
- 文件读取前做 canonicalize，必须位于允许根目录之一。
- 单文件 2MB、最多 64 个依赖；缓存解析结果；返回依赖哈希用于 `id`。

### `render.rs`
- 相机：正交投影；8 个预设视图；可选 `azimuth` + `elevation` 自定义相机；按模型顶点自动适配。
- 转台：`render_turntable` 按给定帧数在 Z 轴周围均匀取方位角，拼成 contact sheet，并可返回每帧供 GIF/视频使用。
- 透明背景：背景 alpha 置 0，下采样时按 alpha 加权，输出 RGBA PNG，便于与参考照片叠加。
- 准备阶段：逐顶点法线（有则用，无则面积加权平均）、逐面法线、合并位置相同但法线拆分的顶点后识别特征边（二面角阈值默认 25°）。
- 光栅化：边缘函数 + 重心坐标；透视无关；深度缓冲；逐像素插值法线；主光/补光/轮廓光 + 环境光 + 漫反射 + 高光/轮廓光；程序化棚拍环境反射（studio/soft/dark/none）+ Fresnel + 金属度/粗糙度；材质预设（product/plastic、matte、metal、chrome、rubber、glossy）；分件颜色从 `Mesh.colors` 按三角形取色；分件材质从 `Mesh.materials`/`material_palette` 选择 preset；双面处理。
- 地面阴影：将网格沿主光投影到 z=min_z 地面，栅格化遮罩、box blur 后压暗背景；再把靠近地面的三角面垂直投影成更紧的接触层并单独 blur，与投射层合成；透明背景不绘制；只用于非透明渲染。
- 特征边：DDA 画线，深度测试带 bias；线宽随超采样缩放。
- 抗锯齿：2×（可配到 4×）超采样后 box downsample。
- 背景：可关闭的垂直渐变（`gradient`）；纯色背景仍由 `background` 控制。
- `render_sheet`：按 `views` 顺序行优先拼四视图。
- `encode_png` 用 `png` crate。

### `export.rs`
- 二进制 STL：80 字节头 + `u32` 三角数 + 每面 50 字节（法线、三顶点、属性）。
- OBJ：`v`、`vn`（若有）、`f`。
- 无 3MF；STEP 由 OCCT 内核通过 Kernel trait 直接读写，不走网格导出器。OBJ 与 GLB 可通过 `import-obj` / `import-glb` 作为 CG 场景网格资产导入；GLB 导出尚未实现。

### `drawing.rs`
- 三个正交视图：TOP（原 XY）、FRONT（X/Z）、RIGHT（Y/Z）；旋转实体后调用 `Kernel::view_paths`/`hidden_view_paths`（OCCT 的 `hlr_paths`/`hlr_hidden_paths`，或 Manifold 的 `project` + `section_paths`）取可见/隐藏折线。
- 额外用中面 Z 半空间切除实体，再取 TOP 投影生成未填充剖面线的 `SECTION A-A`；切除/投影失败时退回三视图。
- 输出 A4 横向 420×297 mm SVG：图框、标题栏、总体投影尺寸、参数 `:tol` 表；OCCT 隐藏线以虚线绘制，曲线离散化，不含剖面线/GD&T。

### 服务端（可选）
- `server.rs`：`tiny_http` 服务端，每个请求一个线程；`Store`（Mutex + LRU 32）。同时提供 `/api/*` 和 `/` 的本地 CG 工作台；`POST /api/assets` 接受带 `X-LingMo-UI` 头的 base64 OBJ/GLB 上传，写入 `out/uploads/`。工作台由 `web/` 源码通过 `include_str!` 内嵌进二进制，不依赖外部 CDN。
- 本地 CG 工作台：左侧示例/源码编辑，中间 Three.js 3D 视口，右侧参数/模型/渲染/AI 检查器；参数面板把编辑后的 `params` 重新提交 `/api/run`；AI 面板通过 `/api/ai/chat` 转发 OpenAI-compatible 请求。
- `server.rs` 对父进程传入的 AI Base URL 和 Key 做最小校验；Key 不写入磁盘/日志。
- `mcp.rs`：stdio 行分隔 JSON-RPC；有会话状态（源码、参数、上次成功模型）。
  - **提交策略**：`ling_run` 提供 source 时更新源码；构建成功才提交参数并更新上次模型。失败时回滚参数、清空上次模型，但保留源码以便重试。
  - `ling_set` 合并参数；`replace: true` 替换；同样只在成功时提交。
  - 成功结果返回文本 JSON + base64 PNG；失败返回 `isError: true`。
- `store.rs`：只有模型结果和网格，渲染不缓存。
- `web/`：内嵌的本地 CG 工作台源码（HTML/CSS/JS + vendored Three.js 0.160.0）；这是引擎的本地客户端，不是第二套几何内核。

---

## 4. 错误设计

```rust
pub struct LingError {
  code: String, message: String, hint: Option<String>,
  loc: Option<Loc>, phase: &'static str, details: Option<JsonValue>
}
```

- `code` 是稳定的机器接口；`message`/`hint` 允许未来本地化而不破坏调用方。
- 评价器在某些操作失败时能给出“你可能想用 X”。
- 模型层补充 `snippet`，并注明来自依赖库的 `sourceFile`。
- 所有“模型能继续修”的问题都用 `ok:false` 而不是 panic 表达。Rust 侧用 `Result` 传播；内核 panic 会被服务边界转成失败响应（尚未加 `catch_unwind` 包裹，这是 TODO）。

---

## 5. 并发与资源

- `Manifold` / `CrossSection` 实现了 `Send + Sync`；HTTP 线程各自持有/共享 `Arc<Store>`。
- 每个 HTTP 请求的构建是独立的；同一源码的 `id` 相同，store 会复用结果（除非被 LRU 淘汰）。
- MCP 单进程单会话，串行处理工具调用，避免参数/源码交错。
- 渲染器内存：`width*height*ss²` 的 RGBA + depth；服务端限制 MCP 尺寸 2400px；HTTP 未硬限制，文档建议 1400 左右。
- 依赖加载有文件数/大小上限；路径越界拒绝。

---

## 6. 测试策略

- 解析器：注释、单位、向量、未闭合、错误位置。
- 语言：参数、组件、默认值、覆盖、`if`、`assert`、`use`、错误码。
- 几何：体积/包围盒/布尔/挤出/旋转/阵列/倒圆，以及与已知公式的误差。
- 渲染：PNG 魔数/尺寸、输出非空、特征边不崩溃。
- 导出：STL 长度/三角数、OBJ 头。
- 示例：全部示例必须 `ok:true` 且体积 > 0。
- 服务端/MCP：健康检查、未知路径、MCP initialize/tools/list/ling_run 基本往返。

（当前仓库内的测试在 `tests/` 下，使用 `cargo test` 运行。）

---

## 7. 文字 / 参考图 / 照片 / 视频 → 建模与商业渲染技能

`skills/product-360-reconstruct/` 是一个独立于引擎的 agent 技能，把「输入文字需求/参考图/照片/视频 → 可编辑 3D 模型 → 商业渲染 + 360° 预测」编码成可复用流程：

- **文字输入**：先产出 `brief.md`（需求、假设、比例、特征清单、尺度证据）；没有尺寸时采用比例模型并标注“未校准”。
- **参考图/照片/视频**：多张照片或视频由技能脚本 `product360.py frames` 抽帧、`sheet` 拼图；`grid` 叠加百分比网格量比例；记录朝向、特征、尺度证据和不可见区域。
- **尺度门禁**：没有用户尺寸或参照物时不伪造精度，交付带“尺度未校准”标记的比例模型。
- **建模**：LingMo `ling_run`（blockout）→ `ling_render`（透明/自定义角度/材质/地面投影）→ 对比参考 → `ling_set` 调参 → 加细节。
- **商业渲染**：用 `material`（product/plastic、matte、metal、chrome、rubber、glossy）与 `shadow` 出 1600×1200 商拍主图，支持透明底和 360° 商拍拼图。
- **360°**：`ling_render`/`lingmo turntable` 生成 12–24 帧 360° 拼图，技能脚本再合成 GIF。
- **交付**：`brief.md`、`.ling`（可复现）、STL/OBJ/GLB（OCCT 内核另可导出 STEP）、商拍图、360° 图/GIF、工程图 SVG（三视图 + 中面剖视，OCCT 含虚线隐藏线）、`report.md`（假设、证据、置信度）。
- **多色分件与网格资产**：模型可用 `paint`/`scene` 为 CAD 分件设置颜色和可选材质，也可用 `import-obj`/`import-glb` 引入 OBJ/GLB 网格；引擎把分件网格合并为带 `colors`/`materials` 的渲染网格。全 CAD 场景仍用 B-rep 并集做 metrics/STEP；含网格场景 `solid=None`，metrics 取组合网格近似，STEP/SVG 不可用。
- **示例**：`examples/briefs/desk-charger.md` → `examples/desk-charger.ling` → `docs/assets/desk-charger-hero.png`，覆盖纯文字需求到商拍图的完整路径。

这是“AI 理解/视觉推理 + 参数化建模”的闭环，不是摄影测量或摄影测量级扫描：可见结构由参考视图约束，背面/内部必须推断并标记。技能会把这一边界写进报告；引擎只提供建模、渲染、比对和 360° 能力。

---

## 8. 未来工作

1. **B-rep 功能补齐**：OCCT 已完成 B-rep 图元/布尔/倒圆/抽壳/STEP/loft 挤出/独立 `loft`/独立 `sweep`/`hole`/`thread`/凸包/方向、最近点、ID 与索引选择/非均匀缩放/原生 slice/原生截面布尔、变换、倒圆倒角、round/miter/bevel/square 偏移，以及 HLR `project`；下一步补 2D hull、自定义拓扑命名，以及带孔 loft/sweep、曲线路径等机械特征。
2. **泛型/ADT 类型系统**：几何种类 + Length/Angle 维度检查已落地；运行时标签化 ADT（`datatype` 构造器、`match`、`variant-*`）与顶层一等函数值/匿名 `lambda`/闭包/直接递归/块内互递归已落地；泛型组件/静态类型参数仍未完成。
3. **函数运行时**：闭包与嵌套 lambda 已支持；继续补常量折叠/并行调度；递归组件仍沿用编译期拒绝策略。
4. **组件库**：已有 `std`（外壳/支架/杯/齿轮）与 `mech`（法兰/阶梯轴/带法兰套筒/隔套/垫圈）；继续增加螺钉柱、键槽、轴承位、卡扣、铰链、接口开孔、标准型材；每个组件都暴露可调参数、`assert` 和可选 `:tol`。
5. **装配体/多色**：已有单点/单轴 `mate` 刚体对齐和带隐藏线/中面剖视的三视图 SVG；下一步增加装配图、零件实例引用与多约束求解，再支持多色材质组和渲染器/导出器材质。
6. **更强的检查**：壁厚分析、悬空/最小特征检测、应力/打印方向估算、干涉检查。
7. **会话记忆**：MCP 会话持久化，允许 AI 在多个进程/客户端间恢复模型与历史。
8. **WASM 引擎**：把 Rust 核心 + Manifold 编到 `wasm32`，让模型在浏览器本地运行；服务端只做可选同步与导出。

---

## 9. 设计取舍记录

- **为什么用 S 表达式而不是 JSON**：括号少、没有键名重复、向量写法短；错误定位简单。代价是 LLM 需要熟悉括号结构，但 `snippet` 和 `suggestion` 弥补了这一点。
- **为什么把 `fillet` 做成形态学**：Manifold 没有拓扑边选择；形态学开运算不需要选择边/面，AI 只需给半径，符合“少给 AI 选边任务”的原则。代价是只对凸边有效、复杂形状慢。
- **为什么不内置 LLM**：引擎保持离线、可审计。MCP 把任意 AI 客户端接进来。
- **为什么引擎没有 UI**：引擎的消费者是 AI/程序/脚本；渲染只产出 PNG。交互界面是可替换的客户端，不应混进核心构建。
- **颜色与材质**：`color` 仍是模型级；`paint`/`scene` 通过合并分件网格 + 逐顶点颜色提供渲染分件颜色。Manifold 的面材质/ID 分组和按分件材质仍未实现。
