# Ling 2 编译器与增量引擎

从 0.2.0 起，Ling 不再是「边读边执行」的树遍历解释器。源码先被编译成一张**内容寻址的功能图（feature graph IR）**，再由增量求值器执行。  
0.3.0 又加入 Length/Angle 维度检查与 Kernel ABI：几何内核可替换，静态单位错误在编译期暴露。  
0.4.0 加入了基于 OpenCASCADE 的 `OcctKernel`、STEP 导入/导出与内核选择。  
0.5.0 加入了 OCCT 多截面 loft 挤出、凸包与按方向/法线选择的 fillet/chamfer。  
0.6.0 扩展了 vendored cadrum 绑定（GTransform、最优包围盒），支持非均匀实体缩放。  
0.6.1 为 OCCT fillet/chamfer 增加了按最近点选择边/面的选择器。  
0.7.0 加入了 OCCT 原生 `slice` 截面（半空间截取的真实 Face，可 extrude/revolve）。  
0.8.0 加入了原生截面布尔（临时棱柱 → 3D 布尔 → 重新切片为原生 Face）。  
0.9.0 加入了原生截面变换、倒圆和倒角。  
0.10.0 加入了原生截面 round/miter 偏移；0.21.0 补齐原生 bevel/square（在 miter 面上用 `BRepFilletAPI_MakeFillet2d` 倒角）。  
0.11.0 加入了基于 OCCT HLR 的 `project` 轮廓投影（预编译 OCCT 不含 TKHLR，vendored cadrum 编译了 OCCT 8.0.2 的 HLR 源码）。  
0.12.0 加入了独立的 `loft` 语言操作（多截面放样，当前限单轮廓截面）。  
0.13.0 加入了独立的 `sweep` 语言操作（3D 折线路径扫掠，当前限单轮廓截面）。  
0.14.0 加入了 `hole` 钻孔特征（盲孔、通孔、沉孔）。  
0.15.0 加入了 `thread` 简化三角牙型内螺纹孔（螺旋扫掠）。  
0.16.0 加入了 `edge-ids`/`face-ids` 拓扑 ID 查询与按 ID/索引的边面选择。  
0.17.0 加入了功能图字节码 VM（默认求值路径），保留树遍历求值器作为对照。  
0.18.0 加入了单点/单轴 `mate` 装配对齐原语（`:from`/`:axis`/`:to`/`:to-axis`/`:roll`/`:flip`），旋转在 builtins 中用轴对齐四元数求解，再通过各内核的 `rotate_solid`/`translate_solid` 执行。  
0.19.0 为 `param` 增加 `:tol` ± 长度公差元数据（写入 `ParamBinding`/`ParamRecord`/IR JSON），并加入 `lib/mech.ling` 机械零件库（法兰、阶梯轴、带法兰套筒、隔套、垫圈）。  
0.20.0 增加工程图 SVG：`Kernel::view_paths` 通过 vendored `hlr_paths` 导出无需闭合的可见 HLR 轮廓/锐边，`src/drawing.rs` 生成 TOP/FRONT/RIGHT 三个视图的 A4 横向图框、投影尺寸和参数公差表；`section_paths` 继续提供截面/网格投影的二维折线导出口。  
0.21.0 补齐 OCCT 原生 2D bevel/square 截面偏移：vendored `face_offset` 在 miter 面上用 `BRepFilletAPI_MakeFillet2d` 对轮廓凸/凹角倒角；原生截面的 extrude/revolve 改为直接对 Face 使用 `BRepPrimAPI_MakePrism`/`MakeRevol`，避免任意边序的串联限制。  
0.22.0 增加工程图的虚线隐藏线：vendored `hlr_hidden_paths` 从 HLR 隐藏轮廓/锐边导出开放折线，`drawing.rs` 将隐藏线画在可见轮廓下方；Manifold 投影没有隐藏线提取，仍只画可见轮廓。  
0.23.0 加入运行时标签化 ADT：`datatype` 注册构造器（字段数），构造器调用编译成带标签的 `variant` 节点；`match` 在编译期展开为标签比较和惰性 `Select` 链，模式字段绑定到 `variant-field` 访问节点；新增 `variant-tag`/`variant-field` 内置操作。  
0.24.0 加入顶层/part `defun`：注册函数表、编译 `Param` 参数节点、函数值节点 `FunctionRef`、直接调用 `Call` 和一等调用 `Apply`；求值器为函数调用创建嵌套求值帧并限制 256 层递归。节点新增 `cacheable` 标记，参数/函数调用相关节点不进入跨构建缓存。  
0.25.0 加入匿名 `lambda`：在顶层/part/component 编译为函数表项并返回 `FunctionRef`；函数体内通过 `function_body_depth` 拒绝嵌套 lambda（`CLOSURE_UNSUPPORTED`），因为当前运行时没有闭包环境。  
0.26.0 支持块内函数前向引用/互递归：编译顶层/part 块时先扫描 `defun` 并在函数表注册占位，随后按顺序编译函数体；`compiled_functions` 防止重复定义。  
0.27.0 加入真正的闭包：函数/lambda 体拥有独立 `frame_id`；lambda 编译时把当前帧可见的局部绑定分配为捕获参数槽，生成 `Closure` 节点按值捕获实际用到的源节点。函数调用帧 = 显式参数 + 捕获值，支持返回闭包和嵌套 lambda。  
0.28.0 加入语义名称选择：`fillet`/`chamfer` 支持 `:face-name` 与 `:edge-name`；名称解析为法线或轴向并复用既有 `FacesNormal`/`EdgesParallel` 选择器，不改变内核 ABI。  
0.29.0 加入锥形沉孔 `:csink`（与 `:cbore` 互斥），并在 `lib/mech.ling` 增加 `hex-nut` 与 `keyed-shaft` 参数化零件。  
0.30.0 加入外螺纹圆杆 `thread-rod`：小径圆柱 + 螺旋牙型脊 + 外径/长度裁切。  
0.31.0 在工程图中加入中面 Z 剖视：对实体做半空间布尔切除后用 HLR 顶视投影，输出未填充剖面线的 `SECTION A-A`。  
0.32.0 在无头渲染中加入三点棚拍光照与材质预设：`product/plastic`、`matte`、`metal`、`chrome`、`rubber`、`glossy`，并通过 `--material`/HTTP/MCP 暴露。  
0.33.0 加入屏幕空间柔和地面投影：把网格沿主光投到地面 z=min_z，栅格化后模糊并压暗背景；透明背景跳过阴影，`--no-shadow`/`shadow=false` 可关闭。  
0.34.0 将 `product-360-reconstruct` 技能扩展为文字需求/参考图/照片/视频入口，并加入商业产品渲染流程（材质、地面投影、高分辨率、360° 商拍）。  
0.35.0 增加纯文字需求的端到端示例 `examples/desk-charger.ling`（配套 `examples/briefs/desk-charger.md` 与商拍图），并在 OCCT/Manifold 两个内核上构建验证。  
0.36.0 在软件渲染器中加入程序化棚拍环境反射、Fresnel、金属度/粗糙度响应；材质从简单高光升级为 PBR 风格近似。  
0.37.0 增加环境预设 `studio`/`soft`/`dark`/`none` 和背景渐变开关 `gradient`，并通过 CLI/HTTP/MCP 暴露。  
0.38.0 加入 `paint`/`scene` 分件颜色：`Mesh.colors` 保存逐顶点颜色，模型把各分件网格合并为带色渲染网格；metrics/STEP 使用分件并集。  
0.39.0 为 `paint` 增加可选 `:material`：`Mesh.materials` 保存逐顶点材质索引，`material_palette` 保存材质 preset；渲染器按分件材质切换响应。  
0.40.0 在屏幕空间投射阴影上增加近地接触层（只让靠近地面的三角面参与垂直投影，单独模糊后与投射阴影合成），并加入首个可复现的 Blender 5.3.1 对照基准。
0.41.0 增加内嵌本地 CG 工作台、`/api/model/<id>/mesh` 的逐顶点颜色/材质字段、URL 查询解码，以及 OpenAI-compatible 的 `/api/ai/chat` 代理；工作台支持 DeepSeek/通义/GLM/Kimi 等国产模型。
0.42.0 增加 OBJ 网格资产导入：`ColoredPart` 的几何变为 `Solid` 或 `Mesh` 枚举，`ModelSuccess.solid` 变为可选；含网格场景用组合网格计算近似指标并省略 STEP/SVG 链接。
0.43.0 增加 GLB（glTF 2.0）几何导入：解析 JSON/BIN chunk、accessor、三角形 primitive、节点层级与 TRS/matrix，转换 Y-up 到 Z-up；忽略材质/纹理/UV/骨骼/动画/压缩。
0.44.0 工作台增加参数面板：读取 `/api/run` 结果中的 `params`，编辑后把当前覆盖参数重新提交给同一构建管线；CG 示例通过参数驱动 OBJ/GLB 角色朝向与高度。
0.45.0 增加 GLB 导出：单节点 glTF 2.0 二进制，POSITION/NORMAL/COLOR_0/索引，Z-up→Y-up，坐标写 mm（`asset.extras.units=mm`）；CLI/HTTP/MCP/工作台链接统一支持。
0.46.0 增加 GLB 节点拆分：`load_glb_nodes` 按节点构建独立网格并附带父级路径名称；`import-glb :split true` 返回 `Scene`，`scene` 展开嵌套拆分场景。
0.47.0 工作台增加 `/api/assets` 本地上传：base64 JSON、32 MB 上限、扩展名与文件名清洗、`X-LingMo-UI` 校验，保存到 `out/uploads/`；UI 插入 import 片段并重跑。
0.48.0 增加分件范围与对象树：`ModelSuccess`/`ModelEntry` 保存 `part_ranges`，`/mesh` 返回 `partRanges`；工作台按名称路径渲染可折叠树并高亮选中分件的索引范围。
0.49.0 增加分件实时变换：`BuildOptions.part_transforms` 按分件名对网格应用 scale→XYZ 旋转→translate 增量，进入模型 ID 哈希；`/api/run` 接受 `partTransforms`，CAD 实体非单位变换返回 `EDIT_UNSUPPORTED`。
0.50.0 增加 GLB 材质颜色：读取 primitive 的 `baseColorFactor` 转 sRGB 逐顶点颜色；`combine_part_meshes` 优先使用网格逐顶点颜色，显式 `:color` 清空材质色并使用分件色。
这张图是引擎的核心产物：它既能被检查，也能被缓存、复用、序列化和增量重算。

```text
Ling source
  → parser (AST + locations + unit suffix)
  → compiler (resolve names, inline components, build DAG, content hash every node)
  → geometry-kind checker (Solid/Section/Number/Vector/...)
  → dimension checker (Length/Angle algebra, unit inference)
  → Program IR
  → lazy graph evaluator (Select/Seq/Assert)
  → content-addressed NodeCache
  → Kernel ABI → ManifoldKernel (mesh) or OcctKernel (B-rep)
  → metrics + mesh → PNG / STL / OBJ / GLB / STEP / SVG 工程图 / HTTP / MCP
```

## 1. IR

`src/ir.rs`：

```rust
enum NodeKind {
    Const(Value),                         // literal or parameter override
    Vector(Vec<NodeId>),                  // runtime vector construction
    Op { name, pos, kw },                 // builtin operation
    Select { cond, then, else_ },         // lazy if
    Assert { cond, message },             // effect; ordering preserved by Seq
    Seq { first, second },                // evaluate first, then second
    Param(usize),                         // function parameter/capture leaf
    FunctionRef(usize),                   // first-class function value
    Closure { function, captures },       // closure value with capture slots
    Call { function, args },              // direct named call
    Apply { callee, args },               // call through a function value
}
```

每个节点有：
- `loc`：文件/行列，用于诊断；
- `hash`：由节点种类、op 名、排序后的关键字、子节点 hash 和常量值计算的 SHA-256 前 128 位；
- `cacheable`：是否允许进入跨构建 `NodeCache`；parameter、函数引用/调用及其祖先为 false。

节点是纯函数（`Seq` 只携带断言效果）。因此同样的结构一定得到同一个 hash；同一个 hash 的节点可以跨构建、跨会话复用结果。函数表和 `cacheable` 标记是 v0.24 为了区分“依赖运行期参数的节点”和“可安全缓存的节点”而加入的。

### 功能图 IR 与字节码求值器

这个领域的核心需求不是通用计算，而是：
- **参数变化时只重算受影响特征**；
- **选择性求值**（`if` 只开路的分支）；
- **可序列化/可检查**的中间表示；
- **按结构哈希做内容寻址缓存**。

功能图继续作为源级 IR；执行侧已把它编译为每个节点一段指令的字节码，由 `src/bytecode.rs` 的栈式 VM 执行。共享节点通过调用帧和结构哈希缓存求值一次；`if` 使用条件跳转保持惰性，`assert` 只在失败分支求值消息。树遍历求值器 `GraphEvaluator` 保留作对照/回归测试，默认引擎使用字节码求值器。函数调用会创建带参数向量和递归深度的嵌套求值器；函数体节点依赖 `Param` 时通过 `Node.cacheable` 避开跨构建缓存。递归组件仍被拒绝，递归函数由 `defun` 函数表支持。

## 2. 编译器

`src/compiler.rs` 把 AST 编译为 `Program`：

- **符号解析在编译期完成**：未知符号/未知操作/组件参数错误/`use` 路径错误都在编译阶段返回（`phase: "compile"`）。
- **组件内联**：组件调用处直接展开函数体，实参作为绑定节点，默认值在定义处按顺序求值。相同子图可通过 hash 复用。
- **递归组件被拒绝**：`RECURSION_UNSUPPORTED`。功能图是有向无环图；递归函数改由 `defun` 函数表和运行时调用帧实现。
- **函数表与函数值**：`defun` 只在顶层/part 注册；进入顶层/part 块时先预声明该块所有 `defun`，因此支持块内前向引用/互递归。函数体编译为 `Param` 叶节点和普通功能图节点。`fact` 作为值产生 `FunctionRef`，`(apply f x)` 和绑定调用 `(f x)` 产生 `Apply`；函数表不进入几何缓存。`lambda` 在顶层/part/component 或函数内编译为匿名函数表项；需要捕获时生成 `Closure` 节点。
- **闭包捕获**：函数/lambda 体使用新的 `frame_id`。编译 lambda 时收集当前帧可见的局部绑定（参数、局部 `define`、内联 component 参数），为它们分配捕获参数槽；编译后从 body 节点图反向找出实际到达的捕获槽，只求值这些捕获源，其余槽传 `Null`。顶层/part 绑定仍通过节点引用捕获，保持惰性。
- **函数限制**：参数只支持位置参数；函数体不能定义函数/组件；函数值依赖当前程序函数表，不能序列化到参数/文件。
- **`use` 是编译期步骤**：当前只接受字符串字面量路径；加载的库 AST 在同一作用域展开，依赖哈希进入模型 `id`。
- **`if` → `Select`**；**断言的顺序由 `Seq` 保证**。块级 `assert` 会被串到最终值前面。
- **ADT 展开**：构造器调用 → `variant` Op（字符串标签 + 字段节点）；`match` → 标签比较 + `Select` 惰性分支；模式字段 → `variant-field` Op。模式分支复用同一个 scrutinee 节点，未命中的分支不会被求值。
- **死代码消除**：块内不是最后一个、且不被引用的表达式不会进入求值路径；参数/`define` 默认值在编译期只生成节点，真正使用到时才求值。因此 Ling 2 是惰性求值语义。
- **元数据**：名称、颜色、模型作用域参数、组件调用参数、已应用的覆盖、依赖文件，都在编译期收集。

当前静态检查范围：
- ✅ 名字/操作/组件参数/重复关键字/路径/组件递归/参数名覆盖/ADT 构造器重名与 `match` 分支 arity/函数名与函数 arity/lambda 参数与闭包捕获槽
- ✅ **几何种类推断与检查**：Number/Bool/Str/Vector/Solid/Section/Null/Any；`extrude`/`revolve`/`loft`/`sweep` 要求截面，`shell`/`slice`/`project`/`hole`/`thread`/`edge-ids`/`face-ids` 要求实体，`offset` 要求截面，布尔运算不允许混用实体与截面，`part`/最终结果在编译期拒绝确定的非实体
- ✅ **Length/Angle 维度代数**：显式单位后缀保留维度；无单位数字/参数按上下文推断；`+`/`-`/比较要求同维度；`*`/`/` 做维度指数运算；`sin/cos/tan` 要求角度，`rotate/twist/ring :angle` 要求角度，`seg/count/scale/miter` 要求无量纲；向量元素维度随向量一起推断；冲突返回 `UNIT_MISMATCH`
- ✅ **向量维度**：`[x y z]` 所有数值元素通过同一维度变量统一；`box`/`move`/`pattern :step` 推断长度，`rotate` 推断角度，`scale`/`mirror` 推断无量纲
- ✅ **运行时标签化 ADT**：`datatype` 构造器、`match` 模式匹配、`variant`/`variant-tag`/`variant-field`
- ✅ **一等函数/递归**：顶层/part `defun`、匿名 `lambda`、闭包、函数名/lambda 作为值、`apply`/绑定调用、直接自递归、块内前向引用/互递归与 256 层深度限制
- ⏳ 泛型/静态类型参数：未实现；组件调用仍编译期内联

## 3. 求值器

默认路径是 `src/bytecode.rs` 的字节码 VM；`src/evaluator.rs` 的递归求值器保留作对照：

- 每个功能图节点编译成一段指令，共享节点通过子程序调用执行；**只求值根节点与断言实际可达的部分**；
- 局部 memo（`NodeId → Value`）避免同一构建内的重复计算；
- 全局 `NodeCache` 以节点 hash 为 key：
  - `get` 命中即复用几何（`Value::Solid(SolidShape)`）；
  - 只有 `Node.cacheable` 的节点会读写全局缓存；依赖 `Param`/`FunctionRef`/`Call`/`Apply` 的节点只使用当前求值器的局部 memo；
  - `insert` 使用 LRU，当前容量 8192 个节点；
  - namespace 包含 `lingmo-51|ir2|<kernel name>|<kernel version>`，避免跨内核误用。
- 函数调用通过嵌套求值器执行：参数向量传入子求值器，子求值器共享 NodeCache 与内核，递归深度上限 256，超出返回 `RECURSION_LIMIT`。
- `Value` 包含数字、布尔、字符串、向量、几何、`Painted`（带颜色分件；几何可为 CAD `Solid` 或 OBJ `Mesh`）、`Scene`（多材质分件场景）、`Function { function, captures }` 与 `Null`；函数 ID 只在当前 Program 的函数表内有效，`captures` 是闭包捕获值。几何使用 `Arc`，`Value` 与 `Engine` 都是 `Send + Sync`；HTTP 线程和 MCP 会话可以共享同一个缓存。

`Engine` API：

```rust
let engine = lingmo::model::Engine::new();
let first = engine.build(BuildOptions { source: Some(src), params: h1, ..Default::default() })?;
let second = engine.build(BuildOptions { source: Some(src), params: h2, ..Default::default() })?;
```

`result.timing` 新增：
- `compileMs`、`evaluateMs`、`extractMs`
- `cacheHits`、`cacheMisses`、`evaluatedNodes`
- `irVersion: 2`

`build_model` 是使用进程级全局 `Engine` 的兼容入口，所以 HTTP 服务器和 MCP 服务器天然共享缓存：修改一个参数时，未受影响的子树直接命中。

## 3.1 Length/Angle 维度系统

`src/dimension.rs` 在 IR 构建后运行，结果写回每个节点的 `dim`：

- **显式单位**：
  - `mm/cm/m/um/in/ft` → Length，数值归一化到 mm；
  - `deg/rad` → Angle，数值归一化到度；
  - 无后缀数字 → 未指定，按上下文推断。
- **几何约束**：`box/square` 尺寸、`cylinder/cone/sphere/torus/circle` 半径高度、`extrude :h`、`poly` 顶点、`move`、`pattern :step`、`ring :radius`、`slice :z`、`fillet/chamfer/shell/offset` 距离都是 Length。
- **角度约束**：`rotate`、`extrude :twist`、`revolve :angle`、`ring :angle`、`sin/cos/tan` 的参数都是 Angle。`loft :z` 是 Length 向量。
- **无量纲约束**：`seg/count/div`、`scale`、`mirror` 方向、`offset :miter`、三角函数的输出、`sqrt` 的标量输入。
- **代数**：`+`/`-`/比较/`min`/`max`/`clamp`/`lerp`/`hypot` 统一操作数维度；`*` 相加指数、`/` 相减指数。例如 `1mm * 1mm` 是 `L^2`，`1mm / 1deg` 是 `L·A^-1`。
- **推断策略**：无单位数字和参数先作为维度变量；几何/角度约束绑定它们；`*`/`/` 中直接书写的无单位字面量优先当作标量因子（例如 `(* 2 wall)`），而参数引用的维度由其他用途推断。
- **错误**：`UNIT_MISMATCH`，编译期阶段，带行列和 `snippet`；例如 `box [10deg 20 30]`、`rotate [10mm 0 0]`、`seg 64mm`。
- **未约束的维度变量**默认无量纲；显式错误优先于静默接受。

## 3.2 Kernel ABI

`src/kernel.rs` 定义了 `Kernel` trait 和两个不透明句柄：

```rust
pub struct SolidShape(Arc<dyn Any + Send + Sync>);
pub struct SectionShape(Arc<dyn Any + Send + Sync>);

pub trait Kernel: Send + Sync {
    fn cube_solid(...) -> SolidShape;
    fn union_solids(&self, shapes: &[&SolidShape]) -> SolidShape;
    fn fillet_solid(...) -> Result<SolidShape, KernelError>;
    fn solid_volume(&self, solid: &SolidShape) -> f64;
    fn solid_mesh(&self, solid: &SolidShape) -> Mesh;
    // ...
}
```

`Mesh.colors` 是可选的逐顶点 RGB 数组；单色模型为 `None`。`scene` 的渲染网格由各分件网格拼接而成，写入颜色；`Mesh.materials` 保存逐顶点材质索引（0 = 全局材质），`material_palette` 保存分件材质 preset 名。

- `ManifoldKernel` 是第一个实现，包含网格 CSG、Minkowski 倒圆/倒角/抽壳、截面偏移、度量与网格化。
- `OcctKernel` 是第二个实现（`src/occt.rs`），通过 vendored cadrum 链接 OpenCASCADE 8.0.2：B-rep 图元、布尔、平移/旋转/均匀缩放/镜像、多截面 loft 挤出（`:twist/:scale/:div`）与独立 `loft`、独立 `sweep`、`hole`/`thread`/`thread-rod` 机械特征、凸包、全边及按 `:edge-axis`/`:face-normal`/`:edge-name`/`:face-name`/`:edge-point`/`:face-point`/`:edge-id`/`:face-id`/`:edge-index`/`:face-index` 选择的 fillet/chamfer、`edge-ids`/`face-ids` 拓扑查询、抽壳、原生截面 `slice`、度量/网格化与 STEP 读写；支持多实体 compound（如 `pattern`/`ring` 产生的离散实体）。
- 内核选择：
  - 启用 `occt` feature（默认）时 `Engine::new()` 默认 OCCT；`Engine::with_kernel(...)` 可注入其他内核；
  - `Engine::occt()`（启用 `occt` feature 时）；
  - CLI 全局 `--kernel occt|manifold`，或环境变量 `LINGMO_KERNEL`。
- STEP：
  - 导出：`Engine::export_step` / Kernel trait；CLI `export --format step`、HTTP `/api/model/<id>/export?format=step`、MCP `ling_export`；
  - 导入：`Kernel::import_step` 与 Ling 内建 `(import-step "part.step")`（别名 `step`）；相对路径按进程工作目录解析。
  - 只有支持 STEP 的内核返回成功；Manifold 返回 `STEP_UNSUPPORTED`。
- 工程图：
  - `Kernel::view_paths` / `hidden_view_paths` 提供三个正交视图的可见/隐藏 HLR 轮廓折线：OCCT 使用 vendored `hlr_paths`/`hlr_hidden_paths`，Manifold 使用 `project` + `section_paths` 且没有隐藏线；`src/drawing.rs` 负责 A4 图框、标题栏、尺寸与参数公差表，并额外从中面 Z 切掉上半部后生成 `SECTION A-A` 顶视剖视。
  - CLI `export --format svg`、HTTP `format=svg`、MCP `ling_export` 的 `svg`；OCCT 输出虚线隐藏线，曲线在 SVG 中离散化；剖视为未填充剖面线的切面投影，不含 GD&T。
- 渲染：
  - `src/render.rs` 使用正交相机和软件光栅化；0.32 起用主光/补光/轮廓光三点棚拍光照，并按材质预设调整环境光、漫反射、高光、金属度和轮廓光强度。
  - 0.36 起每个像素按法线/视线计算反射向量，在程序化棚拍环境（天空/地面渐变 + 主/补/轮廓柔光箱）中采样；金属度控制漫反射权重和高光染色，粗糙度把锐利环境反射混入模糊平均，Fresnel 控制掠射反射。
  - 0.37 的环境预设：`studio`（默认棚拍）、`soft`（更亮更平）、`dark`（暗环境、强对比）、`none`（关闭环境反射）；背景渐变可用 `gradient` 开关关闭为纯色。
  - 材质：`product`/`plastic`、`matte`、`metal`/`steel`、`chrome`、`rubber`、`glossy`/`gloss`；金属/铬材质会用模型颜色给高光染色。
  - 入口：CLI `render/turntable --material`、HTTP `/render?material=`、MCP `ling_run`/`ling_set`/`ling_render` 的 `material`。
  - 地面阴影：把网格三角面沿主光投到 z=min_z 的地面，栅格化成遮罩，再做两次（水平/垂直）box blur 并压暗背景；同时把靠近地面的三角面垂直投影成更紧的接触层，独立 blur 后与投射层合成。它是屏幕空间近似，透明背景跳过；`--no-shadow`/HTTP `shadow=0`/MCP `shadow:false` 可关闭。
- 节点缓存 namespace 包含内核名字和版本。
- 非均匀实体缩放已通过 vendored cadrum 的 `BRepBuilderAPI_GTransform` 支持；平面/多面体结果精确，曲面结果由 OCCT 转为 B-spline，存在其近似误差。`slice` 通过半空间布尔提取真实平面 Face（保留孔），存入原生 section。原生 section 可 extrude/revolve（直接对 Face 使用 `BRepPrimAPI_MakePrism`/`MakeRevol`），也可做原生布尔、变换、倒圆/倒角以及 round/miter/bevel/square `offset`（round=Arc，miter=Intersection，bevel/square 在 miter 面上用 `BRepFilletAPI_MakeFillet2d`；该 2D 算法只处理直线/圆弧边界，B-spline 边界可能失败）；2D hull 仍返回 `KERNEL_UNSUPPORTED`。`project` 使用 OCCT HLR 提取可见轮廓（outline，必要时回退 visible sharp edges），对闭合轮廓按面积选择外轮廓，并用垂直射线是否穿过实体区分孔与凸台轮廓；结果存入原生 section。普通截面的 2D hull 仍委托 Manifold；简单截面（square/circle/poly）保留精确 OCCT profile。
- `:twist/:scale/:div` 通过多截面 loft 实现；均匀缩放圆保持解析圆，非均匀缩放圆会离散为多边形。独立 `loft` 通过显式 `:z` 高度放置截面；当前只接受单轮廓截面，带孔、多轮廓或多面截面返回 `KERNEL_UNSUPPORTED`。独立 `sweep` 先把截面法线对齐到路径首段切线，再平移到路径起点，沿折线路径用 `Frame` 扫掠；当前同样只接受单轮廓截面。`hole` 通过旋转/平移圆柱或沉孔圆柱后做实体减运算实现，`:at`/`:axis` 定义开口与法线，`:through` 用实体包围盒确定切刀长度，两个内核都支持。`thread` 先切大径孔，再沿 OCCT `Edge::helix` 用 `Frame::Torsion` 扫掠封闭三角牙型截面得到螺旋脊，最后与孔后的实体并合；`thread-rod` 则从 `r - tooth` 的小径圆柱出发，沿螺旋线并合向外牙型脊，再与外径/长度的圆柱求交裁切。二者都是简化牙型，不是带公差的 ISO 标准。选择器支持边/面方向、法线、最近点、TShape ID 与迭代索引；`solids_from` 使用浅拷贝以保持 TShape ID 在同一实体节点内跨 builtin 调用稳定，但 ID 不跨构建保证。实体 `hull` 从输入网格顶点计算凸包再缝合为平面 B-rep：多面体输入精确，曲面输入跟随其三角化近似。`fillet`/`chamfer` 的选择器支持方向、法线和最近点，但还不是任意边 ID/名称拾取。

## 3.3 几何内核隔离边界

- `builtins.rs` 中已无 `manifold3d` 直接调用；所有几何操作经 `kernel` 参数进入 trait。
- `model.rs` 的度量、空实体检查、包围盒、网格提取同样通过 trait。
- `kernel.rs` 是 Manifold 后端的唯一直接调用点；`occt.rs` 是 cadrum/OCCT 的唯一直接调用点；builtins、model、render 不知道具体内核类型。
- `supports_step()` 在 `ManifoldKernel` 返回 false，在 `OcctKernel` 返回 true。默认 feature 下 `Engine::new()` 与 CLI 默认 OCCT；`--kernel manifold` / `LINGMO_KERNEL=manifold` / `select_kernel("manifold")` 回退。

## 4. 检查编译产物

```powershell
lingmo ir examples\phone-stand.ling
lingmo ir examples\enclosure.ling --set w=140 --out out\enclosure-ir.json
```

输出包含节点 id、hash、源码位置、摘要和完整 op 参数。你可以在里面看到：
- 哪些节点因为参数变化而改变 hash；
- 组件调用如何被内联；
- `assert` 如何被 `Seq` 串联。

## 5. 验证

- `cargo test`：65 个测试，包含解析、语言、ADT 变体与 `match`、顶层函数/递归/一等函数值/匿名 `lambda`/闭包/互递归、几何、渲染、导出、所有示例、编译器静态错误、几何种类检查、Length/Angle 维度系统、Kernel 注入与内核操作冒烟、OCCT B-rep/STEP/loft/hull/选择器/非均匀缩放/原生 slice/原生截面布尔/变换/倒圆倒角/偏移/HLR 投影/独立 loft/sweep/hole/thread/thread-rod/ID 选择/字节码对照/`mate` 装配对齐/参数公差/`mech` 零件库/带剖视的工程图测试、`Engine` 的 `Send+Sync`、以及**参数变化后复用未受影响子图**的增量测试；另含 OBJ 与 GLB 网格场景导入测试。
- `scripts/mcp-smoke.mjs`：真实 MCP stdio 往返（含 360° 与自定义视角）。
- `scripts/http-smoke.mjs`：真实 HTTP 请求往返，并检查参数变化的缓存命中。

## 6. 仍是路线图的部分（不要误称已完成）

- **泛型**：几何种类与 Length/Angle 维度已推断；运行时标签化 ADT、顶层一等函数值、匿名 `lambda`/闭包、直接递归与块内互递归已实现；泛型组件/静态类型参数仍未完成；
- **字节码优化**：常量折叠、公共子表达式消除、并行调度；
- **B-rep/OCCT 功能补齐**：v0.24 已有 B-rep 图元/布尔/倒圆/抽壳/STEP/loft 挤出/独立 `loft`/独立 `sweep`/`hole`/`thread`/凸包/方向、最近点、ID 与索引选择/非均匀缩放/原生 slice/原生截面布尔、变换、倒圆倒角、round/miter/bevel/square 偏移、HLR `project`、单点/单轴 `mate`、参数 `:tol` 元数据、`mech` 零件库与带隐藏线的三视图 SVG，但 2D hull、自定义拓扑命名、倒角特征库、带孔 loft/sweep、曲线路径、完整装配/剖面线/GD&T/尺寸链仍待实现；
- **递归组件**：组件调用仍内联且递归被拒绝；递归目前通过顶层/part `defun` 函数表和嵌套求值帧实现。闭包已支持；块内前向引用/互递归已支持；
- **持久化缓存**：当前缓存是进程内 LRU；内容寻址格式已经为磁盘缓存/WASM 做好准备。

这些不是「已经做好了」，而是下一阶段明确的工作项。
