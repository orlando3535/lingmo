---
name: product-360-reconstruct
description: Use when the user gives photos or a video of a physical product and wants a 3D model, a 360° reconstruction/prediction, a dimensioned replica, multi-view renders, or a printable STL/OBJ. Also for "看图建模", "照片转3D", "视频转模型", "产品复刻", "360度还原", "背面长什么样", and "reconstruct this product from photos or video". Drives the LingMo Rust engine through MCP or CLI to analyze views, calibrate scale, build parametric Ling, compare renders, and deliver a 360° turntable.
---

# 产品 360° 逆向建模（照片 / 视频 → 可编辑 3D 模型 → 360° 预测）

目标：给 AI 一张照片、多张照片或一段视频，产出**可编辑、可参数化、可导出**的产品模型，并预测整个产品在 360° 下的样子。

引擎是 **LingMo（灵模）**：Rust + Manifold，用 Ling 语言建模，MCP/HTTP/CLI 调用。优先使用已连接的 LingMo MCP 工具；没有 MCP 时使用本机 CLI。

---

## 0. 先认清边界（不要虚假承诺）

- **一张照片不能精确恢复被遮挡的结构和绝对尺寸**。能恢复的是可见比例、轮廓和表面特征；背面/底面是**预测**，必须标注置信度。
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
  source\        # 用户原图/原视频；抽出的帧
  analysis\      # 关键帧拼图、网格图、对比图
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

## 6. 交付

最终回复使用用户的语言（默认中文），包含：

1. **模型摘要**：名称、体积、包围盒尺寸、三角面数、是否多实体。
2. **360° 预测**：附 `360.png`（以及 GIF 如有）；说明这是基于哪些视图、哪些是推测。
3. **证据与假设**：用了哪些照片/帧；尺度依据；不可见区域；取舍（例如“背面按对称+常见形态补全”）。
4. **交付文件**：`model.ling`、`turntable\360.png`、`turntable\360.gif`、`exports\model.stl`、`exports\model.obj`、`report.md`。使用链接指向真实存在的绝对路径。
5. **修改方式**：列出最重要的 `param` 和 `ling_set` 示例，方便用户下一步微调。

如果用户要求的是“精确复制”，而缺少关键视角或尺度依据：先交付一版带置信度标注的模型，明确指出还缺什么，**不要静默把猜测说成测量结果**。

---

## 7. 常见陷阱

- **背面不存在**：单图/正面视频不能证明背面；预测必须标注。
- **单位混淆**：照片像素不是 mm；先校准尺度。引擎内部长度单位是 mm。
- **视角不匹配**：照片是透视/倾斜的；用自定义 `--azimuth`/`--elevation` 近似，而不是直接用 `front` 叠一张 3/4 视角照片。
- **过早倒圆**：`fillet`/`chamfer` 是形态学运算，对复杂形状慢且只处理凸边；先完成主要造型再加。
- **孔没打穿**：圆柱高度要覆盖整个料厚；用 `:center true` 时记住它的中心在原点，不是底面。
- **不要用 `subtract` 把整个模型切空**：`EMPTY_MODEL` 时检查尺寸、位置与高度覆盖。
- **不要提交破面**：最终必须 `ok:true`，`bodies` 与设计一致；导出前用 360° 再检查一次。
- **颜色/logo**：当前 LingMo 只有模型级颜色；不要承诺贴图/丝印级还原，除非后续扩展支持。
- **纹理/材质**：视觉信息不能可靠转成物理材质，报告里说明这是外观近似。

---

## 8. LingMo 参考

- 手册：`ling_manual` 工具，或 `$skillBase\engine\docs\ai-manual.md`
- 语言规范：`$skillBase\engine\docs\LANGUAGE.md`
- 协议（HTTP/MCP）：`$skillBase\engine\docs\PROTOCOL.md`
- 示例：`ling_examples`，或 `$skillBase\engine\examples\`
- 标准库：`$skillBase\engine\lib\std.ling`

当前引擎的核心循环是：`ling_run` 建模型 → 看渲染图/指标 → 修正 → `ling_render` 转 360° → `ling_export` 导出。**不要自己写 3D 生成脚本绕过引擎**；Ling 源码是必须交付、必须可复现的模型产物。
