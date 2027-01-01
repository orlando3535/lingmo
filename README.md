<div align="center">

<img src="./docs/images/lingmo-logo.svg" width="112" height="112" alt="LingMo" />

# AI建模

**LingMo 灵模｜为适配国产模型而设计的自有 AI 建模引擎**

开源、面向 AI agent、代码即模型的自有建模引擎：Ling 2 语言/编译器 · OCCT B-rep / Manifold 双内核 · MCP · 本地 CG 工作台 · 无头渲染 · 适配 DeepSeek / 通义千问 / 智谱 GLM / Kimi。

> 给国产大模型一段文字需求、一张参考图或几张产品照片，它就能用 Ling 2 建模、看渲染、读指标、自己迭代。模型是可版本管理的代码，而不是鼠标操作。

[![License](./docs/images/badges/license.svg)](./LICENSE)
[![CI](https://github.com/orlando3535/lingmo/actions/workflows/ci.yml/badge.svg)](https://github.com/orlando3535/lingmo/actions/workflows/ci.yml)
![Rust](./docs/images/badges/rust.svg)
![OCCT](./docs/images/badges/occt.svg)
![MCP](./docs/images/badges/mcp.svg)
[![Website](./docs/images/badges/website.svg)](https://orlando3535.github.io/lingmo/)

**目录** · [为什么是 LingMo](#why) · [核心能力](#capabilities) · [支持的 Kernel](#kernels) · [Ling 语言](#ling) · [文字/参考图/照片/视频 → 建模](#reconstruct) · [快速开始](#quickstart) · [下载](#download) · [示例](#examples) · [架构一览](#architecture) · [当前限制](#limits) · [路线图](#roadmap) · [相关文档](#docs) · [贡献](#contributing) · [许可证](#license)

[English](./README_en.md)

</div>

> **当前阶段（v0.50.0）**：在对象树、节点拆分、实时变换、参数面板、导出和资产上传之上，新增 **GLB 材质 baseColor 保留**：读取每个 primitive 的 `pbrMetallicRoughness.baseColorFactor` 转为逐顶点颜色，导入角色可保留多材质配色；显式 `:color` 仍会覆盖材质色。示例机器人现在是分部位上色的 GLB 角色。纹理、金属度/粗糙度和 UV 仍未导入，边界见[当前限制](#limits)。

---

LingMo（灵模）是一个用 **Rust** 构建、面向 AI agent 的建模引擎，当前覆盖参数化产品建模并开始提供 CG/游戏工作台能力。它把建模拆成一组 AI 能可靠调用的原语：

- **Ling**：面向 LLM 设计的建模语言（S 表达式、参数化、可复用组件、自检、单位安全）
- **引擎**：Rust + Kernel ABI；默认 OCCT B-rep（OpenCASCADE 8.0.2），可回退 Manifold 网格 CSG；布尔、变换、阵列、倒圆/倒角、抽壳、STEP 读写
- **反馈**：每次构建都返回体积/表面积/包围盒/质心/连通体/亏格/三角面数 + 渲染图 + 结构化错误
- **接口**：MCP（AI 直接调用）、CLI、HTTP API、以及内嵌的本地浏览器 CG 工作台
- **闭环**：`ling_run` → 看渲染图/指标 → `ling_set` 调参 → 再验证 → 导出 STL/OBJ/GLB/工程图 SVG，或在 OCCT 内核下导出 STEP B-rep

![LingMo 示例：手机支架](docs/assets/phone-stand.png)

---

<a id="why"></a>

## 为什么是 LingMo

传统 CAD 是给鼠标和屏幕设计的：点选边、拖拽、菜单、约束对话框。AI 在这些界面上很笨，而且拿不到可靠的结构化反馈。

LingMo 反过来：**引擎本身就是为 AI 设计的，并且优先适配国产模型可直接驱动的自有语言、编译器与工作流**。

DeepSeek、通义千问、智谱 GLM、Kimi/Moonshot 可以通过 MCP 或工作台的 AI 面板驱动同一套自有引擎；工作台里的 AI 只生成 Ling 2 源码，建模、校验、渲染都在本机完成。

1. **语言就是 API**：AI 写出的模型是一段可版本管理、可 diff、可复现的 Ling 源码，而不是一堆鼠标操作。
2. **错误是产品**：每个错误有稳定 `code`、中文 `message`、可执行 `hint`、`snippet` 和行列号。AI 不需要猜“为什么失败”。
3. **让 AI 看见结果**：引擎自带无头渲染器，直接返回 PNG（单视图或四视图）；MCP 返回 image 内容。AI 可以用视觉自检。
4. **参数是第一等公民**：`ling_set` 只改参数、不改结构，适合“再宽一点/再高一点”的连续迭代。
5. **工具面小而稳定**：7 个 MCP 工具覆盖建模、调参、渲染、导出和手册；不暴露复杂的 UI 状态。

---

<a id="capabilities"></a>

## 核心能力

| 能力 | 你能得到什么 |
|---|---|
| **AI 原生接口** | MCP、CLI、HTTP API 和本地 CG 工作台；每次运行返回体积、表面积、包围盒、质心、亏格、三角面数、PNG 视图和稳定错误结构 |
| **Ling 语言** | S 表达式、参数化组件、`use` 标准库、`if` 惰性、`assert` 自检、Length/Angle 单位与编译期维度检查 |
| **字节码执行层** | 功能图 IR 编译为按节点调用的字节码 VM；共享节点按内容哈希缓存，支持增量重算 |
| **OCCT B-rep 内核** | 精确图元、布尔、倒圆/倒角、抽壳、原生截面、HLR 投影、STEP 读写、凸包和机械特征 |
| **Manifold 回退内核** | 网格 CSG、Minkowski 倒圆/倒角/抽壳、截面偏移；无需 OCCT 链接即可工作 |
| **机械特征** | `hole` 盲孔/通孔/圆柱沉孔/锥形沉孔、简化内螺纹 `thread`、简化外螺纹 `thread-rod`、独立 `loft`、3D 折线路径 `sweep`、`pattern`/`ring`，以及单点/单轴 `mate` 装配对齐 |
| **计算机辅助反馈** | 纯 Rust 软件光栅化、三点棚拍光照、程序化环境反射与 studio/soft/dark/none 预设、Fresnel/粗糙度/金属度材质响应（product/plastic、matte、metal、chrome、rubber、glossy）、柔和投射阴影与接触阴影、渐变/纯色背景、四视图 `sheet`、360° 转台、透明背景渲染；不需要浏览器或 GPU |
| **工程图导出** | 基于内核 HLR 的 TOP/FRONT/RIGHT 三视图 + 中面 SECTION A-A 剖视 SVG：A4 横向图框、标题栏、投影尺寸、参数公差表；OCCT 同时输出虚线隐藏线，剖视为未填充剖面线的切面投影，曲线在 SVG 中离散化 |
| **产品建模与渲染技能** | `product-360-reconstruct`：文字需求简报、参考图/照片/视频证据、尺度判断、Ling 建模、商拍材质/阴影、360° 转台 |
| **可复现与安全** | 结果 `id` 由源码/参数/依赖/颜色决定；`use` 路径白名单；MCP 导出只写 `out/` |
| **CG 工作台** | `lingmo serve` 的内嵌本地 Web 工作台：示例/源码编辑、本地 OBJ/GLB 上传、Three.js 3D 视口、对象树/选中高亮、选中对象实时变换、参数面板、模型/分件检查、渲染预览、360° 转台、STL/OBJ/GLB 导出下载、DeepSeek/通义/GLM/Kimi 等国产模型接入；`import-obj`/`import-glb` 导入网格资产并与 CAD 分件组成场景，GLB 保留材质 baseColor |
| **工程接口** | HTTP API、MCP stdio、Python/Node 冒烟脚本、可插拔 Kernel ABI、标准组件库 |

<a id="kernels"></a>

## 支持的 Kernel

| Kernel | 定位 | 当前重点能力 |
|---|---|---|
| **OCCT 8.0.2 / B-rep**（默认） | 精确实体建模与 STEP 交付 | B-rep 图元/布尔、原生 `slice`/截面布尔/变换/倒圆/倒角、round/miter/bevel/square `offset`、HLR `project`、`hole`/`thread`/`thread-rod`、`loft`/`sweep`、ID/索引边面选择、STEP 导入导出 |
| **Manifold / mesh CSG**（`--kernel manifold`） | 快速回退、形态学特征和无 OCCT 构建 | 网格布尔、Minkowski 倒圆/倒角/抽壳、截面布尔/偏移/投影、凸包；不支持 STEP、HLR、B-rep 拓扑 ID、`thread` |

默认构建启用 `occt` feature，CLI 默认走 OCCT；`--kernel manifold` 或 `--no-default-features` 可切到 Manifold。两套后端共享同一套 Ling 语言、编译器、IR、字节码 VM、缓存和协议。

---

## 工程特性

- **Rust 引擎**：Ling 2 编译器 + 功能图 IR + 字节码 VM + 惰性增量求值 + 内容寻址节点缓存；解析器、模型/指标、渲染器、导出器、HTTP/MCP 服务端全部 Rust。
- **Ling 2 编译管线**：源码先编译成可检查的 DAG IR（`lingmo ir` 可导出），再做编译期符号解析与组件内联；`if` 惰性、`assert` 有序、`use` 是编译期库加载；几何种类（Solid/Section/Number/Vector/…）与 Length/Angle 维度在编译期推断并检查，冲突返回 `UNIT_MISMATCH`。
- **Kernel ABI**：`Kernel` trait + 不透明 `SolidShape`/`SectionShape`；builtins 与 model 不再直接调用几何内核；`Engine::with_kernel` 可注入后端，节点缓存按内核名/版本隔离。
- **OCCT/B-rep 后端**：`OcctKernel` 基于 OpenCASCADE 8.0.2（cadrum），提供真实 B-rep 实体、精确布尔、全边及按方向选择边/面的倒圆倒角、抽壳、多截面 loft 挤出与独立 `loft`/`sweep`、`hole` 钻孔、`thread` 内螺纹与 `thread-rod` 外螺纹特征、凸包、度量/网格化；默认 `occt` feature 下 CLI 默认使用它。STEP 导入 `(import-step "file.step")` 与导出 `lingmo export --format step` / HTTP / MCP。
- **增量引擎**：未受参数变化影响的几何节点复用缓存（结果 `timing.cacheHits` 可见），HTTP/MCP 共享同一个缓存；`Value`/`Engine` 是 `Send + Sync`。
- **Ling 语言**
  - `param` / `define` / `component` / `use` / `if` / `assert` / `color` / `datatype` / `match` / `defun` / `lambda` / `apply` / `paint` / `scene`
  - ADT：`datatype` 构造器、`match` 模式匹配、`variant`/`variant-tag`/`variant-field`（运行时标签化；暂无泛型/静态类型参数）
  - 函数：顶层/part `defun`、匿名 `lambda`、闭包、位置参数、函数名作为一等值、`(apply f ...)`、绑定调用 `(f ...)`、直接自递归、块内前向引用/互递归；函数体内的 lambda 捕获函数帧局部值，嵌套 lambda 可用
  - 实体：box/cube、cylinder、cone、sphere、torus
  - 截面：square、circle、poly，`extrude`（OCCT 下支持 `:twist/:scale/:div`）、`revolve`、`loft`、`sweep`、`slice`（OCCT 原生 Face 截面）
  - 机械特征：`hole` 盲孔/通孔/圆柱沉孔/锥形沉孔（`:at` 开口点、`:axis` 外法线、`:cbore [r depth]`、`:csink [r depth]`）；`thread` 简化三角牙型内螺纹孔；`thread-rod` 简化三角牙型外螺纹圆杆（`:r`、`:length`、`:pitch`、`:tooth`、`:at`、`:axis`；仅 OCCT）
  - 布尔：union、subtract、intersect、hull，2D/3D 同构
  - 变换：move、rotate、scale、mirror
  - 装配：`mate` 单点/单轴刚体对齐（`:from`/`:axis`/`:to`/`:to-axis`/`:roll`/`:flip`）
  - 阵列：`pattern` 线性、`ring` 圆周
  - 修形：`fillet` 倒圆、`chamfer` 倒角（OCCT 下可用 `:edge-axis` / `:face-normal` / `:edge-name` / `:face-name` / `:edge-point` / `:face-point` / `:edge-id` / `:face-id` / `:edge-index` / `:face-index` 选择边/面）、`shell` 抽壳、`offset` 截面偏移（round/miter/bevel/square）
  - 拓扑查询：`edge-ids`、`face-ids`（返回当前构建内 OCCT TShape 句柄）
  - 数学：向量/标量运算、三角函数、比较
  - 单位：mm/cm/m/in/ft/um；角度 deg/rad；编译期 Length/Angle 维度代数、向量元素维度推断、几何/角度/无量纲参数校验
  - STEP 导入：`(import-step "part.step")`（别名 `step`），需要 OCCT 内核
- **标准库** `lib/std.ling`：`enclosure`、`phone-stand`、`bracket`、`cup`、`gear`；`lib/mech.ling`：`flange`、`shaft`、`bushing`、`spacer`、`washer`、`hex-nut`、`keyed-shaft`
- **工程公差元数据**：`param`/组件参数支持 `:tol 0.1` 或 `:tol 0.1mm`（± 长度），输出到模型 `params` 与 IR JSON；工程图 SVG 以参数公差表形式展示
- **AI 工具**
  - MCP：`ling_manual`、`ling_capabilities`、`ling_examples`、`ling_run`、`ling_set`、`ling_render`、`ling_export`
  - HTTP：`/api/run`、`/api/model/<id>/mesh`、`/render`、`/export`（含 `format=stl|obj|glb|step|svg`）、`/examples`、`/manual`、`/capabilities`
  - CLI：`run`、`check`、`ir`、`render`、`turntable`、`export`（含 `--format stl|obj|glb|step|svg`）、`serve`、`mcp`、`manual`、`capabilities`、`examples`；全局 `--kernel occt|manifold`
- **渲染器**：纯 Rust 软件光栅化（Z-buffer + 顶点法线 + 特征边 + 2× 超采样 + 主光/补光/轮廓光 + 屏幕空间柔和投射阴影/接触阴影 + 程序化棚拍环境反射），输出 PNG；环境预设 `studio`/`soft`/`dark`/`none`；材质预设 `product/plastic`、`matte`、`metal`、`chrome`、`rubber`、`glossy`，按金属度/Fresnel/粗糙度调整直接光和环境反射；`paint`/`scene` 支持按分件着色和按分件指定材质 preset（写入顶点色 + 材质 palette）；背景可用颜色 + 渐变开关控制；不需要浏览器或 GPU。
- **360° / 多视角**：`turntable` 生成均匀环绕的 360° 拼图；支持自定义 `--azimuth/--elevation`、`--material`、`--environment`、`--no-shadow`、`--no-gradient`、透明背景 `--transparent`，以及 `sheet` 四视图。
- **文字/参考图/照片/视频建模与渲染技能**：`product-360-reconstruct` 把「文字需求/参考图/看视频 → 建模 → 商业渲染 → 预测整圈 360°」固化成可复用的 agent 技能；带文字简报、抽帧、网格、参考对比、转台 GIF 工具脚本。
- **引擎核心与工作台**：核心是库 + CLI + MCP；`lingmo serve` 现在同时提供 `/api/*` 和本地 CG 工作台。工作台是同一引擎的客户端，不修改几何/编译语义。
- **导出**：二进制 STL、OBJ（含法线）、GLB（glTF 2.0 二进制，带法线和逐顶点颜色，坐标写 mm 并转 Y-up）、三视图 + 中面剖视 **SVG 工程图**（OCCT 含虚线隐藏线，Manifold 只含可见轮廓）；在 OCCT 内核下还可导出 **STEP AP214/AP203 实体**（B-rep，非网格）。工程图曲线在 SVG 中按内核轮廓离散化；剖视为未填充剖面线的中面切面投影，还没有 GD&T。
- **可复现**：结果 `id` 由源码、参数、依赖和颜色决定；`geometryHash` 标识网格。
- **安全加载**：`use` 只能读取允许目录；MCP 导出只写入 `out/`。

---

## 引擎核心与本地 CG 工作台

引擎核心仍然由四部分组成：

1. **Rust 库**：`Engine::build()`、编译器、IR、求值器、几何/渲染/导出；
2. **CLI**：`lingmo run/check/ir/render/turntable/export/...`；
3. **MCP**：`lingmo mcp`，给 AI agent 直接调用；
4. **HTTP API + 本地工作台**：`lingmo serve` 同时暴露 `/api/*` 和 `/`。

`lingmo serve` 启动后，浏览器打开 `http://127.0.0.1:4317/` 即可使用 CG 工作台：左侧示例与 Ling 源码编辑，中间 3D 视口，右侧模型/渲染/AI 助手。工作台是引擎的本地客户端，不是另一套几何内核。

![LingMo CG 工作台](docs/assets/workbench.png)

CG 场景可以用 `import-obj` 或 `import-glb` 导入角色/道具网格，再和 `paint` 的 CAD 分件组成 `scene`；示例见 [examples/cg-scene.ling](examples/cg-scene.ling) 与 [examples/cg-scene-glb.ling](examples/cg-scene-glb.ling)（低模机器人资产在 `examples/assets/robot.obj` / `.glb`）。GLB 支持节点层级和 TRS/matrix 变换；加 `:split true` 会按节点返回命名分件（如 `robot/head`、`robot/torso`），并读取每个 primitive 的 `pbrMetallicRoughness.baseColorFactor` 作为逐顶点颜色；显式 `:color` 会覆盖材质色。示例 `robot.glb` 已是分部位上色的多材质角色。这是资产导入和对象拆分，不是从零角色建模。

![CG 场景：OBJ 角色 + 参数化底座](docs/assets/workbench-cg.png)

![CG 场景：GLB 角色 + 参数化底座](docs/assets/workbench-glb.png)

模型参数（`param`）会在右侧“参数”面板列出；修改数值/布尔/字符串/向量后会自动带 `params` 重跑。CG 示例里的 `robot-turn`、`robot-z` 就是可直接调整角色朝向和高度的参数。

![参数面板：调整 GLB 角色朝向](docs/assets/workbench-params.png)

模型检查器底部提供导出链接：STL、OBJ、GLB，以及 B-rep 场景的 STEP / SVG。GLB 导出会保留法线和逐顶点颜色，并把 LingMo 的 Z-up 转为 glTF 的 Y-up；当前使用毫米单位并写入 `asset.extras.units=mm`，不会导出材质 preset、UV 或骨骼。

也可以点击“导入资产”直接选择本机的 `.glb` 或 `.obj`：文件会上传到 `out/uploads/`，并自动把对应 `import-glb` / `import-obj` 片段插入当前源码的第一个 `scene`。上传要求 `X-LingMo-UI: 1` 头，单文件上限 32 MB；如果没有 `scene`，片段会复制到剪贴板而不是破坏源码。

对象/分件区会把 `robot/head` 这类名称按 `/` 显示为可折叠树；点击分件会高亮它在视口里的网格区域（使用 `/mesh` 返回的 `partRanges`）。选中网格分件后，可以直接在“选中对象变换”里编辑平移、XYZ 旋转和缩放增量；`/api/run` 接收 `partTransforms`，重新渲染并进入导出。该变换是实时覆盖（模型 ID 会变化），目前**不写回 Ling 源码**；CAD 实体仍需在源码中修改变换。

![选中对象实时变换](docs/assets/workbench-transform.png)

![对象树与选中高亮](docs/assets/workbench-selection.png)

AI 面板支持 DeepSeek、通义千问（DashScope 兼容模式）、智谱 GLM、Kimi/Moonshot 和自定义 OpenAI-compatible 端点；API Key 只在本机浏览器和本地 `/api/ai/chat` 转发中使用，不写入仓库或日志。详见 [docs/WORKBENCH.md](docs/WORKBENCH.md)。

---

<a id="reconstruct"></a>

## 文字 / 参考图 / 照片 / 视频 → 产品模型与商业渲染

已创建并安装技能 **`product-360-reconstruct`**（DSH 用户技能目录 + 仓库 `skills/`）。它把这条链路固化下来：

```text
文字需求 / 参考图 / 照片 / 视频
  → 写 brief.md（需求、假设、尺度证据、特征清单）
  → 照片/视频：均匀抽帧 + 关键帧拼图（可选用 grid 量比例）
  → 识别朝向、比例、特征、尺度证据（无标尺则提示；不伪造绝对尺寸）
  → 用 Ling 做 blockout（先比例）
  → 渲染对应角度 → 对比参考图 → 调参数/加特征
  → 商业渲染：材质、地面投影、高分辨率主图
  → 360° 转台（12–24 帧）+ GIF
  → 逐视角验证 + 置信度说明
  → 交付 .ling / STL / OBJ / 商拍图 / 360° 图 / 报告
```

在 DSH 或任意接入了 LingMo MCP/CLI 的 agent 里，可以直接说：

> 用 `product-360-reconstruct` 技能，根据这段文字做一个桌面无线充电支架，出一张商用产品渲染图。

> 用 `product-360-reconstruct` 技能，把这些参考图里的产品重建成 3D 模型，并生成 360° 展示图。

一个可复现的纯文字示例见 [examples/briefs/desk-charger.md](examples/briefs/desk-charger.md) 与 [examples/desk-charger.ling](examples/desk-charger.ling)；它由文字简报生成，并按商拍流程渲染：

![文字需求生成的桌面无线充电支架](docs/assets/desk-charger-hero.png)

技能文件：[skills/product-360-reconstruct/SKILL.md](skills/product-360-reconstruct/SKILL.md)  
辅助脚本：[scripts/product360.py](skills/product-360-reconstruct/scripts/product360.py)（抽帧、拼图、网格、参考对比、GIF）

![360° 转台示例](docs/assets/phone-stand-360.png)

**它会先说清楚边界**：纯文字只能定义意图，单张照片不可能凭视觉恢复被遮挡结构和绝对尺寸；视频/多视角能显著提高覆盖度。没有用户给的尺寸或参照物时，技能会要求一个尺度依据，或交付带“尺度未校准”标记的比例模型；背面/底面会标成“inferred”。这样“精确”是指**可验证的比例、可见特征和可复现的模型**，不是把猜测包装成测量。

360° 命令示例：

```powershell
# 360° 拼图 + 每帧（每帧可用于做 GIF/视频）
.\target\release\lingmo.exe turntable examples\gear.ling --frames 12 --elevation 20 --frames-dir out\gear-360-frames --out out\gear-360.png

# 参照照片角度渲染（透明背景，方便叠加对比）
.\target\release\lingmo.exe render examples\gear.ling --azimuth 30 --elevation 15 --transparent --out out\gear-ref.png
```

---

<a id="quickstart"></a>

## 快速开始

### 环境要求

- Rust **1.85+**
- CMake 和一个 C++ 编译器（`manifold3d` 绑定会在首次构建时编译 Manifold C++ 内核）
- 网络（首次构建时，`cadrum` 会下载匹配目标的预构建 OCCT 8.0.2；Linux/Windows/macOS 的常见 64 位目标已覆盖）。离线/只要网格内核时可用 `cargo build --release --no-default-features`，然后加 `--kernel manifold` 使用 Manifold
- 可选：Node.js（仅用于 `prototype-js/` 和辅助脚本；运行主引擎不需要）

#### Windows（MSYS2 UCRT64）

```powershell
# 一次性安装工具链
C:\msys64\usr\bin\pacman.exe -S --noconfirm `
  mingw-w64-ucrt-x86_64-rust `
  mingw-w64-ucrt-x86_64-gcc `
  mingw-w64-ucrt-x86_64-cmake `
  mingw-w64-ucrt-x86_64-ninja

# 每个新终端
$env:PATH = "C:\msys64\ucrt64\bin;$env:PATH"
New-Item -ItemType Directory -Force target\tmp | Out-Null
$env:TMP = "$PWD\target\tmp"; $env:TEMP = $env:TMP
cargo build --release
```

> 如果 CMake 的 C++ 编译器测试报 `Cannot create temporary file in ...`，把 `TMP`/`TEMP` 指向可写目录（上面的 `target\tmp`）后重试。
>
> OCCT 是大型静态库：Windows GNU 的 `ld` 在并行链接多个测试二进制时可能内存不足。仓库的 `.cargo/config.toml` 默认把构建/链接串行化（`jobs = 1`）；如果不想串行，可安装 `mingw-w64-ucrt-x86_64-lld` 并改用 `-C link-arg=-fuse-ld=lld`。

#### Linux / macOS

```bash
# Debian/Ubuntu 示例：sudo apt install build-essential cmake
cargo build --release
```

### 启动

```powershell
# 1) CG 工作台 + HTTP API
.\target\release\lingmo.exe serve
# 工作台: http://127.0.0.1:4317/
# API:    http://127.0.0.1:4317/api/health

# 2) 直接跑一个模型
.\target\release\lingmo.exe run examples\phone-stand.ling
.\target\release\lingmo.exe run examples\gear.ling --set teeth=16 --set r=36
.\target\release\lingmo.exe run examples\phone-stand.ling --json
.\target\release\lingmo.exe ir examples\phone-stand.ling --out out\phone-stand-ir.json

# 3) 渲染
.\target\release\lingmo.exe render examples\gear.ling --view sheet --out out\gear-sheet.png
.\target\release\lingmo.exe render examples\cup.ling --view iso --width 1200 --height 900 --material glossy --out out\cup.png
.\target\release\lingmo.exe turntable examples\gear.ling --frames 12 --elevation 20 --out out\gear-360.png
.\target\release\lingmo.exe render examples\phone-stand.ling --azimuth 30 --elevation 15 --transparent --out out\phone-stand-ref.png

# 4) 导出
.\target\release\lingmo.exe export examples\gear.ling --format stl
.\target\release\lingmo.exe export examples\bracket.ling --format obj
.\target\release\lingmo.exe export examples\cg-scene-glb.ling --format glb --out out\cg-scene-glb.glb
.\target\release\lingmo.exe export examples\flange.ling --format svg --out out\flange-drawing.svg

# 5) OCCT B-rep 内核 + STEP
.\target\release\lingmo.exe --kernel occt run examples\gear.ling --json
.\target\release\lingmo.exe --kernel occt export examples\gear.ling --format step --out out\gear.step
# 让 Ling 模型引用一个已有 STEP：
# (part "imported" (import-step "out/gear.step"))

# 6) MCP 服务器（供 AI 客户端连接）
.\target\release\lingmo.exe mcp
```

Linux/macOS 把 `lingmo.exe` 换成 `./target/release/lingmo`。首次构建会编译 Manifold，并下载/链接预构建 OCCT；之后增量构建很快。若不需要 OCCT，可加 `--no-default-features`。

### 让 AI 使用它

在 Claude Desktop、Cursor、Claude Code 等支持 MCP 的客户端中加入：

```json
{
  "mcpServers": {
    "lingmo": {
      "command": "C:\\path\\to\\lingmo.exe",
      "args": ["mcp"]
    }
  }
}
```

然后要求 AI：

> 先调用 `ling_manual`，再用 LingMo 建模。做出一个 120×80×40 的开口外壳，壁厚 2.5，外圆角 4，底部加两个 6mm 安装孔，然后导出 STL。

AI 会自行循环：`ling_run` → 看渲染图 → 读指标 → 修正 → `ling_set`/`ling_run` → `ling_export`。

MCP 工具和协议细节见 [docs/PROTOCOL.md](docs/PROTOCOL.md)。AI 速查手册原文在 [docs/ai-manual.md](docs/ai-manual.md)。

也可以直接在工作台的 AI 助手面板选择 DeepSeek / 通义 / 智谱 / Kimi，填入 API Key 并描述需求；工作台会把手册作为系统提示交给模型，只接受可运行的 Ling 2 源码，然后由本机引擎校验和渲染。

---

<a id="download"></a>

## 下载

预构建二进制发布在 [GitHub Releases](https://github.com/orlando3535/lingmo/releases)。

| 平台 | 产物 |
|---|---|
| Windows x64 | [lingmo-v0.50.0-windows-x86_64.zip](https://github.com/orlando3535/lingmo/releases/download/v0.50.0/lingmo-v0.50.0-windows-x86_64.zip) |
| Linux / macOS | 从源码构建：`cargo build --release`（需要 CMake 和 C++ 编译器；首次构建会下载/链接 OCCT） |

当前预构建只覆盖 Windows x64；更多平台产物会在后续 Release 补充。二进制包含内嵌 CG 工作台，同时继续支持 CLI、MCP 和 HTTP API。

---

<a id="ling"></a>

## 一个 Ling 模型

```ling
; 纯 Ling：手机支架
(part "phone-stand"
  (param pw 78 "手机宽度")
  (param gap 8 "两侧间隙")
  (param depth 90 "底座深度")
  (param base-t 6 "底板厚度")
  (param back-h 85 "靠背高度")
  (param back-t 6 "靠背厚度")
  (param lip-h 15 "前挡边高度")
  (param lip-t 6 "前挡边厚度")
  (param cable true "是否留充电线孔")
  (color "#f59e0b")

  (define width (+ pw (* 2 gap)))
  (define slab (box [width depth base-t]))
  (define lip (move [0 0 base-t] (box [width lip-t lip-h])))
  (define back (move [0 (- depth back-t) base-t] (box [width back-t back-h])))

  (if cable
    (subtract (union slab lip back)
      (move [(/ width 2) (- depth (/ back-t 2)) (+ base-t 18)]
        (rotate [90 0 0]
          (cylinder :h (+ back-t 2) :r 5 :center true :seg 32))))
    (union slab lip back)))
```

复用标准库：

```ling
(use "std")
(part "enclosure"
  (param w 110)
  (param d 80)
  (param h 42)
  (enclosure :w w :d d :h h :wall 2.4 :floor 2.4 :radius 4))
```

---

<a id="examples"></a>

## 示例

| 示例 | 展示内容 |
|---|---|
| [phone-stand.ling](examples/phone-stand.ling) | 纯 Ling、参数、布尔、旋转圆柱打孔、`if` |
| [enclosure.ling](examples/enclosure.ling) | `use "std"`、参数化外壳、外圆角 |
| [bracket.ling](examples/bracket.ling) | `pattern` 阵列孔、L 形支架 |
| [cup.ling](examples/cup.ling) | 圆柱、抽壳式内腔、`ring` 圆周侧孔 |
| [gear.ling](examples/gear.ling) | 圆周阵列齿形、中心孔、参数化 |
| [flange.ling](examples/flange.ling) | `use "mech"`、机械零件库、`:tol` 公差元数据、圆周螺栓孔 |
| [adt.ling](examples/adt.ling) | `datatype` 构造器、`match` 模式匹配、字段绑定 |
| [functions.ling](examples/functions.ling) | `defun`、递归、函数值作为参数、`apply` 调用 |
| [lambdas.ling](examples/lambdas.ling) | 匿名 `lambda`、函数值作为参数 |
| [closures.ling](examples/closures.ling) | 函数返回闭包、捕获函数参数 |
| [desk-charger.ling](examples/desk-charger.ling) | 文字需求示例：圆角底座、靠背、充电盘、简化接口（简报见 [briefs/desk-charger.md](examples/briefs/desk-charger.md)） |
| [two-tone.ling](examples/two-tone.ling) | `paint`/`scene` 分件颜色与分件材质：双色双材质外壳 |
| [cg-scene.ling](examples/cg-scene.ling) | `import-obj`：OBJ 机器人资产 + 参数化底座的 CG 场景 |
| [cg-scene-glb.ling](examples/cg-scene-glb.ling) | `import-glb :split true`：GLB 机器人拆分对象 + 参数化底座 |
| [flange-drawing.svg](docs/assets/flange-drawing.svg) | 工程图导出示例：TOP/FRONT/RIGHT 三视图与中面 SECTION A-A 剖视、虚线隐藏线、总体尺寸、参数公差表 |

渲染图在 `docs/assets/` 下：

| 手机支架 | 齿轮 | 外壳 | 法兰（mech 库） |
|---|---|---|---|
| ![phone-stand](docs/assets/phone-stand.png) | ![gear](docs/assets/gear.png) | ![enclosure](docs/assets/enclosure.png) | ![flange](docs/assets/flange.png) |

![paint/scene 双色示例](docs/assets/two-tone-hero.png)

---

<a id="architecture"></a>

## 架构一览

```text
Ling 源码 / params
        │
        ▼
  parser (AST + locations)
        │
        ▼
  compiler (符号解析、组件内联、参数覆盖、assert/Seq)
        │
        ▼
  geometry kind checker + dimension checker (Length/Angle)
        │
        ▼
  Program IR (lazy, content-addressed feature DAG)
        │
        ▼
  GraphEvaluator / BytecodeEvaluator ── NodeCache (LRU, cross-build content hash)
        │
        ▼
  builtins ── Kernel trait ── OcctKernel (default) / ManifoldKernel (fallback)
        │
        ▼
  Mesh / 指标 / geometryHash
        │             │
        ▼             ▼
  软件光栅化       HTTP / MCP / CLI
  PNG 渲染        模型缓存与导出 STL/OBJ/GLB/STEP/SVG 工程图
```

- `src/parser.rs`：Ling 读取器，行列定位、单位换算、颜色字面量
- `src/compiler.rs`：Ling 2 编译器：作用域、组件内联、参数覆盖、`part`/`use`/`assert` → 节点图
- `src/ir.rs`：功能图 IR、节点结构哈希、IR JSON
- `src/dimension.rs`：Length/Angle 维度代数与单位推断（`UNIT_MISMATCH`）
- `src/kernel.rs`：可插拔 Kernel trait + ManifoldKernel 实现（直接调用 `manifold3d` 的引擎模块）
- `src/occt.rs`：OCCT B-rep 后端（图元/布尔/倒圆/截面/HLR/机械特征/STEP）
- `vendor/cadrum`：带 LingMo 扩展的 cadrum 0.9.3 副本；预构建 OCCT 缺少的 HLR 源码随仓库提供
- `src/evaluator.rs`：功能图求值器 + 跨构建内容寻址节点缓存
- `src/bytecode.rs`：功能图到字节码的编译器和栈式 VM（默认求值路径）
- `src/builtins.rs`：全部内建原语及其元数据（几何计算全部委托给 Kernel）
- `src/model.rs`：`Engine`、构建管线、指标、哈希、错误格式化
- `src/render.rs`：软件渲染 + PNG
- `src/export.rs`：STL / OBJ
- `src/drawing.rs`：HLR 可见/隐藏轮廓三视图 + 中面剖视工程图 SVG（A4、标题栏、尺寸、参数公差表）
- `src/server.rs`：HTTP API 与内嵌 CG 工作台服务端（tiny_http；AI 代理 `/api/ai/chat`）
- `web/`：内嵌 CG 工作台前端（HTML/CSS/JS + vendored Three.js）
- `src/mcp.rs`：MCP stdio 服务器与会话状态
- `src/store.rs`：HTTP 模型 LRU 缓存
- `lib/std.ling`：标准组件库
- `lib/mech.ling`：机械零件库（法兰、阶梯轴、带法兰套筒、隔套、垫圈、六角螺母、键槽轴，参数带 `:tol`）
- `docs/`：语言规范、AI 手册、协议、架构

详细设计见 [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md)、[docs/ENGINE.md](docs/ENGINE.md)；语言规范见 [docs/LANGUAGE.md](docs/LANGUAGE.md)；变更见 [CHANGELOG.md](CHANGELOG.md)。

---

<a id="limits"></a>

## 当前限制（说在前面）

v0.50.0 是**双内核**引擎：默认启用的 `occt` feature 让 CLI/库默认走 OCCT B-rep；传 `--kernel manifold`（或构建时 `--no-default-features`）切到 Manifold 网格 CSG。它不是替代 SolidWorks 的完整高端 CAD：

- **OCCT 后端 v1 的覆盖范围**：B-rep 图元、布尔、平移/旋转/均匀缩放/镜像、非均匀实体缩放、多截面 loft 挤出（`:twist/:scale/:div`）与独立 `loft`（`:z` 指定截面高度）、独立 `sweep`（3D 折线路径）、`hole` 钻孔、`thread` 内螺纹和 `thread-rod` 外螺纹特征、凸包、按方向/法线/最近点/ID/索引选择边或面的 fillet/chamfer、`edge-ids`/`face-ids` 拓扑查询、抽壳、度量/网格、STEP 读写、原生 `slice` 截面，以及基于 OCCT HLR 的 `project` 轮廓投影。独立 `loft`/`sweep` 当前只支持单轮廓截面；`thread`/`thread-rod` 是简化三角牙型 B-rep 内外螺纹，不是带公差的 ISO 认证螺纹。
- **精度说明**：实体 `hull` 是网格顶点凸包缝合出的平面多面体（多面体输入精确，曲面输入跟随三角化）；`:scale [sx sy]` 作用在圆上时会把圆离散为多边形；非均匀实体缩放通过 OCCT `BRepBuilderAPI_GTransform` 实现，平面/多面体精确，曲面会转成 B-spline 并带入 OCCT 的近似误差；选择器支持方向、法线、最近点、边/面 ID、迭代索引和语义名称（top/bottom/front/back/left/right、x/y/z 轴别名，也支持中文上面/底面/前面/后面/左面/右面）；用户自定义拓扑命名尚未实现。
- **2D 截面**：`slice` 产生 OCCT 原生截面（Face，包含孔），可 `extrude`/`revolve`；`union`/`subtract`/`intersect`、`translate`/`rotate`/`scale`/`mirror`、`fillet`/`chamfer` 都已走原生 OCCT 路径（截面挤出临时棱柱 → 3D 操作 → 重新切片为原生 Face）。`offset` 的 `round`/`miter`/`bevel`/`square` 四种 join 都走原生 OCCT（round=Arc、miter=Intersection，bevel/square 在 miter 面上用 `BRepFilletAPI_MakeFillet2d` 倒角；`:seg`/`:miter` 不生效）；2D `hull` 仍未原生。BRepFillet2d 只处理直线和圆弧边界，含 B-spline 边界的原生截面 bevel/square 可能返回错误。
- 默认 `occt` feature 下，CLI 和 `Engine::new()` 走 OCCT；需要 Manifold 的网格 CSG/Minkowski 形态学倒圆时，用 `--kernel manifold` 或 `LINGMO_KERNEL=manifold`。OCCT 覆盖补齐前，Manifold 仍是完整回退路径。
- 没有草图约束求解、完整装配图/多约束求解（已有单点/单轴 `mate` 对齐原语）、多色装配树、文字实体；工程图目前是带虚线隐藏线的 HLR 三视图 SVG，并带中面 SECTION A-A 剖视投影，但剖视未填充剖面线，尚无 GD&T、尺寸链与自动公差标注；Manifold 工程的工程图不含隐藏线；参数公差以表格形式出现，尚未做尺寸链分析；没有 Blender 那样的通用建模/雕刻/动画能力。
- **CG/游戏工作台边界**：已支持 OBJ 与 GLB 网格资产导入，GLB 可读取节点层级和 TRS/matrix 变换，并可用 `:split true` 拆成带父级路径的平坦命名分件，保留 `baseColorFactor` 逐顶点颜色；但没有从零角色建模、雕刻、绑定、动画、毛发/布料/模拟，也没有 FBX/外部 glTF、可编辑树形场景层级、对象变换 gizmo、纹理/UV/金属度-粗糙度工作流。AI 面板只生成 Ling 2 源码，需用户自行提供模型 API Key；不会把“有网页界面”等同于“已经是完整 CG 套件”。
- 渲染材质是程序化的 PBR 风格近似（含金属度/Fresnel/粗糙度和程序化环境反射），不是 HDRI/路径追踪级 PBR 或真实环境反射；地面阴影是屏幕空间投射近似 + 接触层（透明背景不绘制），没有真正的自阴影贴图、环境遮蔽、全局光照或景深；`paint`/`scene` 支持分件颜色和分件材质 preset，但没有贴图/UV 或每面材质。
- 已有一个可复现的单场景 Blender 基准（flange，同相机/同尺寸；无 HDRI/无地面/近似灯光，见 [docs/BLENDER.md](docs/BLENDER.md) 和 [benchmarks/blender](benchmarks/blender/README.md)），但它不是全面像素级基准，也不构成“超越 Blender”的证据。
- 倒圆/倒角在 OCCT 下是精确 B-rep 全边操作，并支持 `:edge-axis`/`:face-normal`/`:edge-name`/`:face-name`/`:edge-point`/`:face-point` 筛选；在 Manifold 下仍是形态学开运算（只对凸边有效），筛选会返回 `KERNEL_UNSUPPORTED`。
- 圆形/球面在 OCCT 图元中是精确解析几何；Manifold 下是分段近似。截面布尔后的轮廓受 Manifold 离散化影响。
- 引擎本体在本机运行；只有用户在 AI 面板配置并调用外部国产模型 API 时才会访问网络。
- 文字/参考图/照片/视频重建是**AI 理解 + 参数化建模的闭环**，不是摄影测量/激光扫描：精度取决于输入信息、视角覆盖与尺度参照；不可见区域是推断。
- 静态检查已覆盖**几何种类 + Length/Angle 维度 + 向量元素维度**；字节码 VM 已实现；运行时标签化 ADT 变体/`match`、顶层一等函数值/`lambda`/闭包、直接递归与块内前向引用/互递归已实现；但泛型/静态类型参数仍未实现。
- 组件递归在 Ling 2 中仍被明确拒绝（`RECURSION_UNSUPPORTED`）；递归通过顶层/part `defun` 的函数表实现。闭包只捕获函数帧内实际用到的局部值（在 lambda 值创建时求值），顶层/part 绑定仍通过节点引用；函数值不能序列化到参数/文件；函数调用深度上限 256。
- 机械精细建模需要自定义拓扑命名、倒角特征库、完整装配图/多约束求解、剖面线/GD&T 工程图和尺寸链；语义方向名称与边/面 ID/索引选择已支持，但 ID 是当前构建中的 OCCT TShape 句柄，不跨构建稳定；装配已有单点/单轴 `mate` 刚体对齐，但还不是多约束求解器；`thread`/`thread-rod` 只是简化 B-rep 内外螺纹，不等于标准螺纹公差；这些仍是下一阶段，不应把当前 B-rep 后端宣传成已经超过 SolidWorks/Blender。

<a id="roadmap"></a>

## 路线图

按当前优先级：

1. **B-rep 功能对齐**：OCCT 原生 2D hull、自定义拓扑命名、倒角特征库、抽壳开口、带孔 loft/sweep 与曲线路径。
2. **机械特征库**：已新增 `lib/mech.ling`（法兰、阶梯轴、带法兰套筒、隔套、垫圈、六角螺母、键槽轴）；继续补轴承位、卡簧、倒角标注等参数化特征（优先在 OCCT 后端实现精确特征）。
3. **泛型/静态 ADT 类型系统**：在几何种类 + 维度检查之上补齐泛型组件与静态类型参数；运行时 ADT 变体/`match` 已实现。
4. **函数运行时**：顶层一等函数值、匿名 `lambda`、闭包、`apply`、直接递归与块内前向引用/互递归已实现；继续补类型系统和更多字节码优化。
5. 完整装配图、实例、多约束求解、多色材质、尺寸链与剖面线/GD&T 工程图（已有 `mate` 对齐原语、带隐藏线的三视图和中面剖视 SVG）。
6. 标准组件库扩展（外壳螺钉柱、铰链、卡扣、接口开孔）。
7. 更强的视觉反馈（剖面线、GD&T 标注、爆炸图）。

---

<a id="docs"></a>

## 相关文档

| 文档 | 内容 |
|---|---|
| [docs/README.md](docs/README.md) | 文档目录与写作约定 |
| [docs/ai-manual.md](docs/ai-manual.md) | AI agent 的 Ling 速查与建模工作流 |
| [docs/LANGUAGE.md](docs/LANGUAGE.md) | Ling 2 语法、单位、维度和内建操作 |
| [docs/ENGINE.md](docs/ENGINE.md) | 编译器、功能图、字节码 VM、缓存与内核设计 |
| [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) | 模块地图、数据流与工程边界 |
| [docs/PROTOCOL.md](docs/PROTOCOL.md) | HTTP API、MCP 协议与 AI 代理 |
| [docs/WORKBENCH.md](docs/WORKBENCH.md) | CG 工作台、视图/渲染面板、国产模型接入与当前 CG 边界 |
| [docs/BLENDER.md](docs/BLENDER.md) | LingMo 与 Blender 的诚实能力差距、首个可复现基准与后续计划 |
| [benchmarks/blender](benchmarks/blender/README.md) | Blender 5.3.1 Cycles 对照脚本与复现命令 |
| [docs/MECHANICAL.md](docs/MECHANICAL.md) | `mech` 机械零件库和参数/公差元数据 |
| [docs/ROADMAP.md](docs/ROADMAP.md) | 当前状态与下一步路线 |
| [CHANGELOG.md](CHANGELOG.md) | 版本变更记录 |
| [skills/product-360-reconstruct/SKILL.md](skills/product-360-reconstruct/SKILL.md) | 文字/参考图/照片/视频 → 建模 + 商业渲染 + 360° 技能 |
| [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) | 第三方组件与许可证 |

<a id="contributing"></a>

## 贡献

我们欢迎 Issue、文档、代码和真实使用反馈。

- 缺陷/建议：[GitHub Issues](https://github.com/orlando3535/lingmo/issues)；
- 开发流程和代码约定：[CONTRIBUTING.md](CONTRIBUTING.md)；
- 给 AI 贡献者的仓库说明：[AGENTS.md](AGENTS.md)；
- 提交 PR 前请运行 `cargo fmt --check` 和 `cargo test --all-targets`；
- 安全问题请按 [SECURITY.md](SECURITY.md) 私下报告，不要公开提交 Issue。

大型功能建议先开 Issue 讨论设计；涉及 OCCT/Manifold 精度边界的改动，必须在文档和测试中说明精确路径与近似路径。

## 社区与支持

- 问题与功能请求：[GitHub Issues](https://github.com/orlando3535/lingmo/issues)
- 版本发布：[GitHub Releases](https://github.com/orlando3535/lingmo/releases)
- 支持说明：[SUPPORT.md](SUPPORT.md)
- 行为准则：[CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md)

如果 LingMo 对你的 AI 建模工作有帮助，欢迎给仓库点一个 Star，或提交一个真实的产品重建案例。

---

## 开发与测试

```powershell
cargo test                                  # 单元/集成测试（默认启用 OCCT）
cargo test --all-targets --no-default-features  # 只测试 Manifold 回退内核
cargo run --release -- check examples\gear.ling
```

项目目录里保留了一个早期 Node.js 原型 `prototype-js/`，用于对照语言与渲染算法；**产品实现以 Rust 版 `src/` 为准**。

---

<a id="license"></a>

## 许可

MIT。详见 [LICENSE](LICENSE)。

第三方组件：
- [Manifold](https://github.com/elalish/manifold) 几何内核 — Apache-2.0
- [`manifold3d`](https://crates.io/crates/manifold3d) Rust 绑定 — Apache-2.0
- [OpenCASCADE](https://dev.opencascade.org/) 几何内核 — LGPL-2.1（含 OCCT LGPL exception）
- [`cadrum`](https://crates.io/crates/cadrum) Rust 绑定 — MIT；仓库内 `vendor/cadrum` 是带 LingMo 扩展的 0.9.3 副本（GTransform、最优包围盒）
- 许可文本见 `licenses/`；第三方说明见 `THIRD_PARTY_NOTICES.md`。
- Rust crates：`serde_json`、`sha2`、`png`、`clap`、`tiny_http`、`base64`
