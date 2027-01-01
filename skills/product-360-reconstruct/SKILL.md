---
name: product-360-reconstruct
description: Use when the user describes a product in text or gives one or more reference images/photos/videos and wants a 3D model, a commercial product render, a 360° reconstruction/prediction, a dimensioned replica, multi-view renders, or a printable STL/OBJ. Also for "文字建模", "参考图建模", "商品图渲染", "产品渲染", "出一张产品图", "看图建模", "照片转3D", "视频转模型", "产品复刻", "360度还原", "背面长什么样", and "reconstruct this product from text/photos/video". Drives the LingMo Rust engine through MCP or CLI to turn a brief or reference into parametric Ling, render/compare/iterate, and deliver commercial renders plus a 360° turntable.
---

# 产品建模与商业渲染（文字 / 参考图 / 照片 / 视频 → 可编辑 3D 模型 → 商业图 + 360° 预测）

目标：给 AI 一段文字描述、一张参考图、多张照片或一段视频，产出**可编辑、可参数化、可导出**的产品模型，并产出商业产品渲染图和整个产品在 360° 下的样子。

引擎是 **LingMo（灵模）**：Rust + OCCT/Manifold 双内核，用 Ling 语言建模，MCP/HTTP/CLI 调用。优先使用已连接的 LingMo MCP 工具；没有 MCP 时使用本机 CLI。

可视化工作台（可选）：运行 `lingmo serve` 后打开 `http://127.0.0.1:4317/`，可编辑源码、查看 3D 视口、调材质/阴影并预览渲染；AI 面板可接 DeepSeek/通义/GLM/Kimi。自动化流程仍优先 MCP/CLI。

CG/角色资产：`import-obj` 可导入 OBJ，`import-glb` 可导入 glTF 2.0 GLB（支持节点层级/TRS 和 baseColorFactor 逐顶点颜色，显式 `:color` 可覆盖）；`import-glb :split true` 可按节点拆成带父级路径的平坦命名分件（如 `robot/head`），再与 `paint` 的 CAD 分件放在同一个 `scene`。工作台的“导入资产”按钮可上传本机 OBJ/GLB 到 `out/uploads/` 并插入 scene；对象/分件区按名称路径显示可折叠树，点击可分件高亮；选中网格分件后可在“选中对象变换”里实时编辑平移/旋转/缩放（覆盖，不回写源码）。含网格的场景会省略 STEP/SVG；工作台参数面板可修改 `param` 并自动重跑（例如 CG 示例的 `robot-turn` / `robot-z`）；导出支持 STL/OBJ/GLB，GLB 保留法线和逐顶点颜色（mm、Y-up）。目前不支持 FBX、可编辑树形层级、骨骼/蒙皮或从零角色建模。

---

## 0. 先认清边界（不要虚假承诺）

- **一张照片不能精确恢复被遮挡的结构和绝对尺寸**；纯文字同样只能定义意图，不能证明细节。能恢复的是可见比例、轮廓和表面特征；背面/底面/内部是**预测**，必须标注置信度。
- **绝对尺寸必须要有尺度依据**：用户给的尺寸、照片中的标尺/硬币/A4 纸，或多视角几何约束。没有依据时不要编造“精确毫米数”；要么先问用户，要么给出“比例模型”，明确声明尺度未校准。
- 视频/多视角照片显著优于单张照片：用它们补全侧面、背面、顶部和细节。
- 材质、颜色、光泽只能视觉近似；运动部件（铰链、滑轨、风扇）默认建模为静态，除非用户说明。
- 这是**外观/结构逆向**，不是测量级扫描。最终报告必须写出假设、证据、未验证区域。

---

## 1. 快速开始

### 找到引擎

本技能自带一个**完整、免安装的 LingMo 引擎**（可执行文件 + DLL + 标准库 + docs + examples）：

```powershell
# 技能加载结果里的 Base directory，例如 C:\Users\<你>\.dsh\skills\product-360-reconstruct
$skillBase = "<skill-base>"
$lingmo = Join-Path $skillBase "engine\lingmo.exe"
$helper = Join-Path $skillBase "scripts\product360.py"
```

1. 若当前工具列表有 `ling_manual`/`ling_run`/`ling_set`/`ling_render`/`ling_export`（或带 `mcp__lingmo__` 前缀的同类工具）：优先直接用 MCP 工具，速度更快，也能保留会话参数。
2. 否则用上面的 `$lingmo ...` CLI；**不需要** MSYS2/PATH 或 cargo，目录里已带运行所需 DLL。
3. 第一次使用先读手册：
   - MCP：调用 `ling_manual`（或 `ling_capabilities`）
   - CLI：`& $lingmo manual`

> 如果 `engine\lingmo.exe` 被移走，可用环境变量 `LINGMO_BIN` 指定的引擎，或仓库里的 `dist\win64\lingmo.exe`；但默认不需要这样做。

### 工作目录

在用户工作区创建本次任务目录，例如：
```text
<workspace>\reconstruct\<slug>\
  source\        # 用户原图/参考图/原视频；抽出的帧
  analysis\      # 关键帧拼图、网格图、对比图
  brief.md       # 文字需求/参考图/照片提炼出的设计简报与假设
  model.ling     # 最终模型
  renders\       # 单视图/对比渲染
  turntable\     # 360° 拼图、每帧、GIF
  exports\       # STL/OBJ
  report.md      # 假设、证据、置信度、交付物
```
不要覆盖用户的原文件。所有输出路径都写绝对路径。

### 辅助脚本

技能自带 `scripts/product360.py`（需要 Python 3 + Pillow；视频还需要 ffmpeg/ffprobe）：

```powershell
python $helper -h
```
子命令：
- `frames`：视频均匀抽帧 + 关键帧拼图
- `sheet`：多图拼图
- `grid`：给参考图加百分比网格，便于量比例
- `compare`：参考图 vs 渲染图（并排 + 叠加）
- `gif`：把 `turntable` 帧合成 GIF

> 下文用 `$helper` 代表该脚本路径，`$lingmo` 代表 LingMo 可执行文件。

---

## 1.5 输入模式：文字、参考图与混合输入

### 纯文字需求

用户可能只发来一段商品描述，例如“一个桌面无线充电支架，底座是圆角方形，背面有 Type-C 接口，正面是 15° 斜面，深灰色哑光塑料”。这时没有像素证据，工作顺序是：

1. **先写 `brief.md`**，不要直接开始堆几何。至少提取：
   - 产品类别 / 用途 / 目标场景；
   - 朝向与摆放方式（哪面是正面、顶部、底部、背面）；
   - 总体比例（例如宽:深:高 ≈ 1.0 : 0.8 : 0.6）；
   - 必要特征清单（接口、按键、孔、槽、脚垫、散热栅、倒角、圆角、卡扣、logo 区域）；
   - 颜色 / 材质 / 表面处理（哑光、亮面、金属、橡胶等）；
   - 用户给出的尺寸；没有尺寸就明确写“未校准”并采用一个合理的默认比例；
   - 明确标注哪些是用户要求、哪些是 AI 的推断。
2. 把全部主尺寸写成 Ling `param`，例如 `(param width 100 "整体宽度")`、`(param depth (* width 0.8))`、`(param height (* width 0.6))`，方便后续用 `ling_set` 快速改。
3. 先做 blockout，再做特征；每轮渲染后自检 `volume / size / bodies / genus`。
4. 没有尺寸依据时，不要输出“精确尺寸”的口吻；报告写“比例模型，绝对尺度未校准”，并列出假设。只有尺度是任务关键且无法从上下文推断时，才问用户一个最关键的问题。
5. 如果描述可以直接映射到标准组件（外壳、支架、杯子、齿轮等），可以优先复用 `std`/`mech` 库，但必须确认几何语义匹配，不要为了复用而扭曲需求。

仓库里有一个可复现的纯文字示例：`examples/briefs/desk-charger.md`（设计简报）与 `examples/desk-charger.ling`（生成的模型）；可把它当作 `brief.md` → Ling 模型 → 商拍图的参考路径（引擎安装包里的 `examples` 目录也有同名文件）。

`brief.md` 建议模板：

```markdown
# 设计简报
- 产品：
- 用途/场景：
- 朝向：前 / 上 / 右
- 比例：宽:深:高 =
- 尺寸：width = 100 mm（假设，未校准）
- 必要特征：
  - [ ] ...
- 颜色/材质：
- 明确要求：
- AI 推断：
```

### 参考图模式

- 单张参考图只提供可见轮廓、比例和表面信息；背面、底面、内部和绝对尺寸仍然是推断。
- 多张参考图 / 多视图优先用 `$helper sheet` 拼在一起检查，必要时用 `$helper grid` 加百分比网格量比例。
- 如果多张图只是**风格参考**（不是同一件商品），只取它们的设计语言、材质和配色，不要声称还原了某件具体产品；在 `brief.md` 中写明这一点。
- 有照片/视频时，继续执行第 2 节的证据采集流程；文字中给出的尺寸和约束优先级高于从照片估读的比例。

### 混合输入

优先级从高到低：用户明确尺寸/功能约束 → 多视角几何证据 → 单视角可见比例 → 产品常识与对称推断。发生冲突时，在报告中指出冲突，而不是默默忽略。

---

## 2. 证据采集（先看，再动手）

### 视频
```powershell
python "$helper" frames "<video>" --out-dir "<case>\source\frames" --count 12 --cols 4 --contact-sheet "<case>\analysis\contact-sheet.png"
```
- 先用视觉检查拼图；再按需打开单帧看细节。
- 选帧标准：尽可能均匀覆盖 360°；清晰、无运动模糊；包含正面/侧面/背面/顶部/底部（如果有）。
- 如果视频只拍摄正面，不要假装有背面数据；背面标注“推测”。

### 多张照片
```powershell
python "$helper" sheet <图1> <图2> <图3> --out "<case>\analysis\reference-sheet.png" --cols 3
```

### 比例辅助
```powershell
python "$helper" grid "<case>\source\front.jpg" --out "<case>\analysis\front-grid.png" --cols 10
```
网格是**归一化比例**，不是毫米。用它量：高宽比、深度估计、特征位置（例如按键在 73% 高度处）。

### 必须记录的分析结果

- 产品类别 / 功能
- 朝向：哪个面是前、上、左、右
- 总体比例：高:宽:深（相对）
- 可见/半可见/推测的特征（孔、槽、按键、接缝、散热栅、脚垫、螺丝、卡扣、接口）
- 表面处理：颜色、光泽、倒角/圆角、纹理
- 尺度证据：已知尺寸、标尺、参照物、或“没有”
- 运动/活动部件
- 拍摄相机：大致是正交还是透视；每个视图的近似方位角/仰角

---

## 3. 尺度门禁（Precision Gate）

在做第一版模型前检查：

1. 用户给了至少一个真实尺寸？→ 用它建立比例。
2. 照片里有已知尺寸的参照物（硬币、A4、尺子、标准接口）？→ 量出来，记录估读误差。
3. 有多个正交/环绕视角能给出几何约束？→ 可以改善比例，但仍不等于带标定的摄影测量。
4. 以上都没有？→ **先问用户一个最关键的尺寸或请求一张带尺子的照片**。如果用户要求直接做，则做比例模型并在报告顶部写“绝对尺度未校准（unverified）”。

建模前把所有尺寸需求写成一组 `param`，例如 `(param width 100 "整体宽度")`、`(param height 0.62*width)`，这样后续 `ling_set` 可以快速校准。

---

## 4. 建模：先块面，后细节

Ling 的约定（详细语法看 `ling_manual`）：
- 单位 mm，Z 向上；`box` 默认从原点展开；`cylinder` 底面在 z=0。
- `(part "name" (param ...) (color ...) geometry...)`
- `(use "std")` 可复用 `enclosure`、`bracket`、`cup`、`gear` 等组件（不要硬套，要看是否适配产品）。
- 组件参数用 `:name value` 传；最后一条几何表达式必须是实体。
- 不确定的尺寸用参数；关键约束用 `assert`。

### 第一版：Blockout（只做主体比例）

- 选择最接近的基元：厚板、盒、圆柱、圆台、挤出截面、旋转体。
- 用 `union` 组合主体，先不做小孔、纹理、圆角。
- 用 `(part "...")` 暴露 5–10 个参数（宽/深/高/厚度/圆角等）。
- 渲染并对比：
```powershell
& $lingmo run model.ling
& $lingmo render model.ling --view front --transparent --out renders\front.png
& $lingmo render model.ling --view right --transparent --out renders\right.png
& $lingmo render model.ling --view top --transparent --out renders\top.png
```
- 照片角度不是标准视图时，用自定义方位角/仰角：
```powershell
& $lingmo render model.ling --azimuth 30 --elevation 15 --transparent --out renders\ref-angle.png
```
- 对比：
```powershell
python "$helper" compare --reference "<ref>" --render renders\front.png --out analysis\front --scale 1.0 --offset 0,0
```
先看 `analysis\front-side.png` 和 `analysis\front-overlay.png`。必要时用 `--scale` / `--offset` 手动对齐（不改变模型，只用于比较）。

**比例循环**：渲染 → 叠加/并排 → 调参数（优先 `ling_set`）→ 再渲染。每轮只改一个主要比例，避免同时改太多导致无法归因。

### 第二版：主要特征

按证据添加：
- 贯穿孔/盲孔/沉孔（圆柱差集；注意高度覆盖料厚）
- 槽/凹腔（盒差集或 `extrude` 截面）；开口要做穿一点点，避免留下薄盖
- 凸台/筋/脚垫（盒/圆柱 `union`）
- 按键/接口/散热格栅（`pattern`、`ring`、`poly`、`(slice ...)` 检查内部）
- 圆角/倒角（`fillet`/`chamfer`；只在形状稳定后施加；优先对简单毛坯倒圆）
- 旋转体（杯子/把手/瓶盖）：`(revolve profile :angle 360)`，截面 x=半径、y=高度
- 复杂截面：`(poly [[x y] ...])` 配合 `extrude`；需要时先 `offset` 截面

细节阶段的自检：
- `genus`：孔会增加亏格；确认孔的数量与类型。封闭实体应有 `NoError` 且 `bodies` 符合预期。
- `volume` / `size` 与块面阶段相比不应出现数量级跳变。
- 用 `slice` 观察内部结构：`(slice model :z <高度>)` 再 `extrude` 成薄片渲染。
- 对尺寸/壁厚/孔位写 `assert`；不要把错误留到最终版本。

---

## 5. 360° 预测与验证

### 生成 360°
CLI：
```powershell
& $lingmo turntable model.ling --frames 12 --elevation 20 --width 1400 --height 1050 --out "<case>\turntable\360.png" --frames-dir "<case>\turntable\frames"
python "$helper" gif --frames-dir "<case>\turntable\frames" --out "<case>\turntable\360.gif" --fps 2 --size 480
```
MCP：
```json
{"name":"ling_render","arguments":{"turntable":true,"frames":12,"elevation":20,"width":1400,"height":1050}}
```
- 至少 12 帧（可到 24）；仰角通常 15°–25°，也可以做一圈 0° 水平视角用于轮廓检查。
- 检查：有没有缺失的背面、翻转的法线、悬浮的零件、意外的 `bodies > 1`、孔没有打穿、薄壁被切穿。
- 对看不见的区域，用对称性、相邻视图和产品常识推断；在报告中明确标成“inferred”。

### 用参考图验证

对每个参考视图：
1. 估计照片的方位角/仰角，用 `--azimuth`/`--elevation` 渲染；
2. 用 `compare` 并排/叠加；
3. 检查主要特征在画面中的相对位置（用 `grid` 量百分比）；
4. 如果透视很强，优先比较轮廓和相对比例，不要追求像素级重合。

### 导出

```powershell
& $lingmo export model.ling --format stl --out "<case>\exports\model.stl"
& $lingmo export model.ling --format obj --out "<case>\exports\model.obj"
```

如果使用 MCP 的 `ling_export`，它默认写入技能引擎自己的 `engine\out\`；把返回的文件复制到 `<case>\exports\`，或改用上面的 CLI `--out`，确保交付路径在用户工作区里。

### 完成检查表

- [ ] 每个参考视图都有对应渲染与对比
- [ ] 主要可见特征全部出现（列出清单逐项打勾）
- [ ] 尺度已校准，或在报告显著位置标明“未校准”
- [ ] 360° 拼图/GIF 无缺面、无多余体、无翻转
- [ ] `bodies`/`volume`/`size` 与设计意图一致
- [ ] STL/OBJ 非空，并确认单位（mm）
- [ ] 背面/底面/内部等不可见区域已标注“inferred”

---

## 5.5 商业产品渲染（商拍）

用户说“商品图”“商拍”“产品渲染”“出一张产品图”时，模型必须先通过上面的 360° 结构检查；然后按这一节出图。

### 材质与光照

LingMo 的渲染器是三点棚拍光照（主光 + 补光 + 轮廓光），并带程序化环境反射、金属度/粗糙度/Fresnel 近似：

| `material` | 适合 |
|---|---|
| `product` / `plastic` | 塑料外壳、消费电子、家居产品（默认） |
| `matte` | 哑光塑料、软触感、磨砂表面 |
| `metal` / `steel` | 机加工金属、工具、金属支架 |
| `chrome` | 高反射金属、镜面装饰件 |
| `rubber` | 橡胶、硅胶、脚垫 |
| `glossy` / `gloss` | 高光塑料、亮面外壳 |

- 这些是程序化 PBR 风格近似（环境反射 + 金属度/粗糙度/Fresnel），不是 HDRI 或路径追踪级 PBR；金属/铬材质的高光按模型颜色染色。
- 地面投影是屏幕空间投影近似，默认开启；透明背景会自动跳过；没有环境遮蔽/全局光照/景深。
- 环境反射可用 `environment` 选择 `studio`（默认棚拍）/`soft`（更亮更平）/`dark`（暗环境、强对比）/`none`（关闭环境反射）；背景可用 `background` 指定颜色，并用 `gradient` 开关切换渐变/纯色。
- 分件颜色/材质可以用 `(scene (paint "#..." body :material "matte") (paint "#..." accent :material "glossy"))` 声明；几何布尔要先在 `paint` 之前完成。未写 `:material` 的分件继承全局材质；没有贴图/UV，不要承诺贴图或 logo 印刷级还原。

### CLI 出图

```powershell
# 默认商拍主图（高分辨率）
& $lingmo render model.ling --view iso --width 1600 --height 1200 --material product --out renders\hero-product.png

# 金属/亮面产品
& $lingmo render model.ling --view iso --width 1600 --height 1200 --material metal --out renders\hero-metal.png

# 指定与参考图相近的相机角度
& $lingmo render model.ling --azimuth 35 --elevation 18 --width 1600 --height 1200 --material glossy --out renders\hero-angle.png

# 透明底素材（不绘制地面投影，便于合成）
& $lingmo render model.ling --view iso --width 1600 --height 1200 --material product --transparent --out renders\hero-transparent.png

# 关闭地面投影（不需要阴影的版面）
& $lingmo render model.ling --view front --width 1600 --height 1200 --material product --no-shadow --out renders\front-clean.png

# 暗环境反射 + 纯色深背景（科技感/金属产品）
& $lingmo render model.ling --view iso --width 1600 --height 1200 --material metal --environment dark --background "#111827" --no-gradient --out renders\hero-dark.png
```

### MCP 出图

```json
{"name":"ling_render","arguments":{"view":"iso","width":1600,"height":1200,"material":"metal","shadow":true}}
{"name":"ling_render","arguments":{"azimuth":35,"elevation":18,"width":1600,"height":1200,"material":"glossy","transparent":false}}
{"name":"ling_render","arguments":{"turntable":true,"frames":24,"elevation":20,"width":1600,"height":1200,"material":"metal"}}
```

- MCP 的 `width`/`height` 上限是 2400；商拍建议至少 1600×1200。
- 360° 商拍拼图用 `turntable: true` + `frames: 24`；需要逐帧/视频时用 CLI `--frames-dir` 再配合 `$helper gif`。
- 透明底用于排版/合成；白底或渐变底用于直接交付；需要地面投影时不要加 `--transparent`。

### 商拍自检

- 背景干净，主体完整，不被裁切；
- 颜色与需求/参考一致；
- 材质是否符合产品类型（塑料不要选 chrome，除非是装饰件）；
- 地面投影是否存在、方向是否合理（默认在主体侧后方）；
- 透明底 PNG 的 alpha 是否正确，合成素材中是否有地面投影残留；
- 高分辨率图里边缘/孔是否清晰，是否出现渲染伪影。

---

## 6. 交付

最终回复使用用户的语言（默认中文），包含：

1. **模型摘要**：名称、体积、包围盒尺寸、三角面数、是否多实体。
2. **360° 预测**：附 `360.png`（以及 GIF 如有）；说明这是基于哪些视图、哪些是推测。
3. **商业渲染**：附商拍主图（如 `renders\hero-product.png`），说明使用的 `material`、相机角度、是否开启地面投影；如有透明底图也列出。
4. **证据与假设**：用了哪些文字需求/照片/帧；尺度依据；不可见区域；取舍（例如“背面按对称+常见形态补全”）。
5. **交付文件**：`brief.md`、`model.ling`、`turntable\360.png`、`turntable\360.gif`、`renders\hero-*.png`、`exports\model.stl`、`exports\model.obj`、`report.md`。使用链接指向真实存在的绝对路径。
6. **修改方式**：列出最重要的 `param` 和 `ling_set` 示例，方便用户下一步微调。

如果用户要求的是“精确复制”，而缺少关键视角或尺度依据：先交付一版带置信度标注的模型，明确指出还缺什么，**不要静默把猜测说成测量结果**。

---

## 7. 常见陷阱

- **背面不存在**：单图/正面视频/纯文字都不能证明背面和内部；预测必须标注。
- **纯文字不是尺寸依据**：用户没说尺寸时，默认参数只是假设；报告中要写“比例模型/未校准”，不要把假设当测量。
- **单位混淆**：照片像素不是 mm；先校准尺度。引擎内部长度单位是 mm。
- **视角不匹配**：照片是透视/倾斜的；用自定义 `--azimuth`/`--elevation` 近似，而不是直接用 `front` 叠一张 3/4 视角照片。
- **过早倒圆**：`fillet`/`chamfer` 是形态学运算，对复杂形状慢且只处理凸边；先完成主要造型再加。
- **孔没打穿**：圆柱高度要覆盖整个料厚；用 `:center true` 时记住它的中心在原点，不是底面。
- **不要用 `subtract` 把整个模型切空**：`EMPTY_MODEL` 时检查尺寸、位置与高度覆盖。
- **不要提交破面**：最终必须 `ok:true`，`bodies` 与设计一致；导出前用 360° 再检查一次。
- **颜色/logo**：LingMo 支持模型级 `color` 和分件级 `paint`/`scene` 颜色 + 材质 preset；没有贴图/UV/丝印，不要承诺印刷级还原，除非后续扩展支持。
- **纹理/材质**：材质是 PBR 风格近似（环境反射 + 金属度/粗糙度/Fresnel），不是 HDRI/路径追踪级 PBR；视觉信息不能可靠转成物理材质，报告里说明这是外观近似。
- **透明底与地面投影**：`transparent: true` 会跳过地面投影；如果透明素材需要阴影，说明这是引擎当前边界，或用非透明底交付再后期处理。

---

## 8. LingMo 参考

- 手册：`ling_manual` 工具，或 `$skillBase\engine\docs\ai-manual.md`
- 语言规范：`$skillBase\engine\docs\LANGUAGE.md`
- 协议（HTTP/MCP）：`$skillBase\engine\docs\PROTOCOL.md`
- 示例：`ling_examples`，或 `$skillBase\engine\examples\`
- 标准库：`$skillBase\engine\lib\std.ling`

当前引擎的核心循环是：`ling_run` 建模型 → 看渲染图/指标 → 修正 → `ling_render` 转 360° → `ling_export` 导出。**不要自己写 3D 生成脚本绕过引擎**；Ling 源码是必须交付、必须可复现的模型产物。
