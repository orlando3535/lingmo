# LingMo 协议：HTTP API 与 MCP

LingMo 同时暴露三种接口，它们调用同一个 Rust 引擎、同一套 Ling 语言：

- **CLI**：人/脚本使用（`lingmo [--kernel occt|manifold] run/render/export/serve/mcp`）
- **HTTP**：浏览器 CG 工作台 + 程序化 API（`/api/*`）
- **MCP**：AI 客户端通过 stdio 使用（推荐给 AI）

所有模型构建共享同一组语义与结果结构，详见 `docs/LANGUAGE.md`。

---

## 1. HTTP API

默认监听 `http://127.0.0.1:4317`。所有响应带 CORS `*` 头。

### `GET /api/health`
```json
{"ok":true,"name":"lingmo","version":"0.49.0","kernel":"OpenCASCADE 8.0.2 (cadrum 0.9.3+vendor)","kernelName":"occt","supportsStep":true}
```

### `GET /api/manual`
返回 `docs/ai-manual.md`（text/markdown）。

### `GET /api/capabilities`
返回语言元数据、约定和操作列表：
```json
{
  "language": "Ling",
  "version": "0.49.0",
  "kernel": "manifold3d 4.0.0",
  "conventions": {...},
  "groups": [{"group":"shape","items":[{"name":"box","signature":"...","description":"..."}]}]
}
```

### `GET /api/examples`
返回示例列表：
```json
{"ok":true,"examples":[{"name":"gear","title":"直齿圆柱齿轮（Spur Gear）"}]}
```

### `GET /api/examples/<name>`
返回 `{"ok":true,"name":...,"title":...,"source":"..."}`。

### `POST /api/assets`

本地上传 `.glb`/`.obj` 网格资产，供后续 `import-glb` / `import-obj` 使用。必须带 `X-LingMo-UI: 1`（与 `/api/ai/chat` 相同的本机工作台校验），否则 403。请求体是 JSON：

```json
{"name": "character.glb", "data": "<base64>"}
```

- `data` 是文件内容的 base64；解码后上限 32 MB，请求体上限 48 MB。
- 扩展名只接受 `.glb`/`.obj`；文件名只保留安全字符，保存到 `<包根>/out/uploads/<name>[-N].<ext>`，不覆盖已有文件。
- 成功返回相对路径和字节数，例如 `{"ok":true,"name":"character.glb","path":"out/uploads/character.glb","kind":"glb","bytes":12345}`。
- 该相对路径可由 `import-glb` / `import-obj` 解析；HTTP 不直接暴露任意文件下载。

### `POST /api/run`
请求：
```json
{
  "source":"(part \"box\" (box [10 20 30]))",
  "params":{"w":120},
  "partTransforms":{"robot/head":{"translate":[0,0,20],"rotate":[0,0,0],"scale":[1,1,1]}}
}
```
- `source` 必填（内联源码）；`params` 可选。
- `partTransforms` 可选：按分件名对**网格分件**应用实时增量变换，顺序为 scale → XYZ 欧拉旋转（度）→ translate；scale 必须为正数；未知分件名忽略；对 CAD 实体给非单位变换会返回 `EDIT_UNSUPPORTED`。变换会进入模型 ID 哈希，但不会回写 Ling 源码。
- 成功返回构建结果，并附带 `links`：
```json
{
  "ok": true,
  "id": "a1b2…",
  "model": { "...": "..." },
  "source": "...",
  "links": {
    "mesh": "/api/model/<id>/mesh",
    "render": "/api/model/<id>/render?view=iso",
    "sheet": "/api/model/<id>/render?sheet=1",
    "svg": "/api/model/<id>/export?format=svg",
    "stl": "/api/model/<id>/export?format=stl",
    "obj": "/api/model/<id>/export?format=obj",
    "glb": "/api/model/<id>/export?format=glb",
    "step": "/api/model/<id>/export?format=step"
  }
}
```
`step` 链接只在当前内核支持 STEP（OCCT）时出现。`step`/`svg` 链接只对含 B-rep 实体的场景出现；含 OBJ/GLB 网格资产的场景会在 `model.solid=false` 下省略这两个链接，并返回 `MESH_ASSET` 警告。`model.parts[]` 中每一项包含 `name`、`color`、`material`、`geometry`（`solid` 或 `mesh`）；`import-glb :split true` 生成的分件 `name` 可含 `parent/child` 路径。
- 失败返回 `{"ok":false,"errors":[...]}`，HTTP 状态仍为 200（便于前端处理）。

### `GET /api/model/<id>/mesh`
返回：
```json
{
  "positions": [x,y,z,...],
  "indices": [i,j,k,...],
  "normals": [nx,ny,nz,...] | null,
  "colors": [[r,g,b], ...] | null,
  "materials": [0, 1, 0, ...] | null,
  "materialPalette": ["matte", "glossy"],
  "vertexCount": 123,
  "triangleCount": 456,
  "partRanges": [
    {"vertexStart": 0, "vertexCount": 72, "indexStart": 0, "indexCount": 216}
  ]
}
```
`colors` 是逐顶点 sRGB 颜色（单色模型为 `null`）；`materials` 是逐顶点材质 palette 索引（0 表示继承渲染器全局材质）；`materialPalette` 是分件材质 preset 名列表；`partRanges` 与 `model.parts[]` 顺序对应，给出每个分件在合并网格中的顶点/索引范围，供工作台选中高亮使用。

### `GET /api/model/<id>/render`
查询参数：
- `view`：`iso`、`iso2`、`front`、`back`、`right`、`left`、`top`、`bottom`
- `sheet=1`：四视图拼图（顺序：iso、front、top、right）
- `w`、`h`：像素尺寸；默认 900×675（sheet/turntable 为 1400×1050）
- `color`：覆盖颜色（`#RRGGBB` 或颜色名）
- `material`：渲染材质，`product`/`plastic`、`matte`、`metal`/`steel`、`chrome`、`rubber`、`glossy`/`gloss`
- `environment`：环境反射预设，`studio`（默认）、`soft`、`dark`、`none`
- `gradient`：背景是否使用渐变，默认 `1`；`0` 为纯色背景
- `shadow`：是否绘制地面投影，默认 `1`；`0` 关闭（透明背景自动跳过）
- `views`：sheet 的自定义逗号分隔视图列表，例如 `iso,right,top`
- `azimuth` + `elevation`：自定义相机（度）。azimuth 从 +X 转向 +Y；elevation 为相对 XY 平面的仰角；必须同时提供
- `transparent=1`：透明背景（RGBA PNG）
- `turntable=1` 或 `frames=<n>`：360° 转台拼图；`frames` 默认 12，范围 3..72
- `elevation`：turntable 的相机仰角；默认 20

返回 `image/png`。模型构建时会按 `model.color` 自动使用颜色。查询参数会进行 URL 百分号解码（例如 `color=%23ff0000`）。

示例：
```text
/api/model/<id>/render?view=sheet
/api/model/<id>/render?azimuth=30&elevation=15&transparent=1
/api/model/<id>/render?turntable=1&frames=12&elevation=20
/api/model/<id>/render?view=iso&material=metal&environment=dark&gradient=0&shadow=1
```

### `GET /api/model/<id>/export?format=stl|obj|glb|step|svg`
返回二进制 STL、文本 OBJ、GLB、STEP B-rep 或三视图 + 中面剖视工程图 SVG；`Content-Disposition` 为附件。GLB 是 glTF 2.0 二进制，带法线和逐顶点颜色，坐标写 mm 并转换 Z-up→Y-up，不导出材质 preset/UV/骨骼。`step` 需要 OCCT 内核（`--kernel occt` / `LINGMO_KERNEL=occt`），否则返回 `STEP_UNSUPPORTED`；网格场景（含 OBJ/GLB）没有 B-rep 实体，`step`/`svg` 返回 400（`STEP_UNSUPPORTED`/`DRAWING_UNSUPPORTED`），STL/OBJ/GLB 仍可用。`svg` 是 A4 横向图框 + 标题栏 + 三视图尺寸 + 中面 `SECTION A-A` + 参数公差表；OCCT 同时输出虚线隐藏线，Manifold 只输出可见轮廓；曲线在 SVG 中离散化；剖视未填充剖面线，不含 GD&T。

### 浏览器 CG 工作台
`GET /` 返回内嵌的 CG 工作台（源码见 `web/`）：示例项目、Ling 源码编辑、Three.js 3D 视口、模型指标/分件树、渲染面板与 AI 助手。`/app.js`、`/styles.css`、`/vendor/three.module.js`、`/vendor/OrbitControls.js` 都由二进制内嵌，不依赖外部 CDN 或网络。

### `POST /api/ai/chat`
OpenAI-compatible 聊天代理，供工作台调用国产模型（DeepSeek、通义千问 DashScope 兼容模式、智谱 GLM、Kimi/Moonshot 或自定义 Base URL）。

请求头必须带 `X-LingMo-UI: 1`（只允许本地工作台使用，避免任意网页把这个端点当代理）；请求体：
```json
{
  "baseUrl": "https://api.deepseek.com",
  "model": "deepseek-chat",
  "apiKey": "sk-...",
  "temperature": 0.2,
  "messages": [{"role": "user", "content": "..."}]
}
```
返回 `{"ok":true,"content":"...","model":"..."}`；失败返回 `{"ok":false,"error":"..."}`。后端把请求转发到 `{baseUrl}/chat/completions`（如果 Base URL 已经以 `/chat/completions` 结尾则不重复拼接），API Key 只在本机转发，不写入仓库或日志。API Key 由浏览器 localStorage 保存，使用共享电脑时请自行清理。

模型缓存为最近 32 个，过期后返回 404（重新运行即可）。

---

## 2. MCP 服务器

启动：
```powershell
lingmo mcp
```
或：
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
- 传输：stdio；每行一个 JSON-RPC 2.0 消息。
- 日志只写 stderr，stdout 只输出协议消息。
- 服务器是**有会话状态**的：最近一次源码、参数和成功构建的模型会被保留。
- 重启进程会丢失会话状态；AI 应保留源码，或通过 `ling_examples` 重建。

### 初始化
`initialize` 返回：
- `protocolVersion`（回显客户端请求）
- `capabilities.tools.listChanged = false`
- `serverInfo { name: "lingmo", version }`
- `instructions`：提示 AI 先读 `ling_manual`

### 工具

#### `ling_manual`
无参数。返回 Ling 速查手册。

#### `ling_capabilities`
无参数。返回操作、签名与别名。

#### `ling_examples`
`{ "name"?: string }`
- 不传：列出示例
- 传 `name`：返回完整源码

#### `ling_run`
```json
{
  "source": "…",
  "params": {"w": 120},
  "render": true,
  "view": "iso",
  "width": 900,
  "height": 675,
  "sheet": false,
  "turntable": false,
  "frames": 12,
  "azimuth": null,
  "elevation": null,
  "transparent": false,
  "material": "product",
  "environment": "studio",
  "gradient": true,
  "shadow": true
}
```
- `source` 可选：提供时创建/替换当前模型并重置参数（未给 `params` 则为空）；省略时用当前源码与参数重跑。
- `params` 可选：参数覆盖。
- `render` 默认 true；成功时返回文本摘要 + base64 PNG image 内容。可用 `turntable/frames` 生成 360° 拼图，用 `transparent` 透明背景，用 `azimuth/elevation` 指定相机角度，用 `material` 选择 `product/plastic`、`matte`、`metal`、`chrome`、`rubber` 或 `glossy` 材质，用 `environment` 选择环境反射预设，用 `gradient` 控制背景渐变，用 `shadow` 控制地面投影。
- 成功文本摘要：
```json
{"ok":true,"id":"…","model":{...},"kernel":"manifold3d 4.0.0","warnings":[]}
```
- 失败：`isError: true`，文本包含完整结构化错误（含 `source`、`snippet`）。失败时源码会保留，但“上次成功模型”会被清空。

#### `ling_set`
```json
{"params": {"w": 130}, "replace": false, "render": true, "view": "iso"}
```
- 需要已有当前源码。
- 默认合并参数；`replace: true` 时整体替换。
- 成功才提交参数并更新模型；失败时恢复旧参数并清空上次成功模型。
- 典型循环：`ling_set` 调大/调小参数，查看新渲染图与指标。

#### `ling_render`
```json
{"view": "sheet", "width": 1400, "height": 1050, "source": "可选", "params": {...}}
```
- 渲染当前模型；`source` 存在时先用它构建（参数重置为传入的 `params` 或空）。
- `sheet: true` 或 `view: "sheet"` 输出四视图拼图。
- `turntable: true` + `frames`：输出 360° 拼图；`elevation` 默认 20。
- `azimuth`/`elevation`：自定义相机角度；`transparent: true`：透明背景；`material`：渲染材质；`environment`：环境预设；`gradient: false`：纯色背景；`shadow: false`：关闭地面投影。
- 返回文本元数据 + image 内容。

#### `ling_export`
```json
{"format": "stl", "name": "bracket", "source": "可选"}
```
- `format` 可取 `stl`、`obj`、`glb`、`step`、`svg`（STEP 需 OCCT 内核；SVG 是工程图；GLB 带法线/顶点色，单位 mm）。
- 写入 `<LingMo 包根>/out/<name>.<ext>`，返回绝对路径和字节数。
- `source` 存在时先构建（参数为空）。

### 错误行为

- 未知工具 → 工具结果 `isError: true`，文本“未知工具”。
- 协议级错误（无效 JSON、未知 method）→ JSON-RPC error 对象。
- 工具执行错误（建模失败、参数错误）→ 正常 `tools/call` 响应，`isError: true`，内容为结构化文本。
- 图像通过 `{"type":"image","data":"<base64>","mimeType":"image/png"}` 返回。

---

## 3. CLI

```text
# 全局可选：--kernel occt（B-rep/STEP，默认 feature 下默认）或 --kernel manifold（网格回退）
lingmo --kernel occt run <file> [--set k=v] [--json] [--render out.png]
lingmo check <file> [--json]
lingmo ir <file> [--set k=v] [--out ir.json]
lingmo render <file> [--view iso|sheet] [--sheet] [--width N] [--height N] [--color #RRGGBB] [--material product|matte|metal|chrome|rubber|glossy] [--environment studio|soft|dark|none] [--no-gradient] [--no-shadow] [--azimuth DEG] [--elevation DEG] [--transparent] [--out png]
lingmo turntable <file> [--frames 12] [--elevation 20] [--width 1400] [--height 1050] [--material ...] [--environment ...] [--no-gradient] [--no-shadow] [--frames-dir DIR] [--out png]
lingmo export <file> [--format stl|obj|glb|step|svg] [--out path]
# STEP 示例：lingmo --kernel occt export examples\gear.ling --format step --out out\gear.step
# 工程图示例：lingmo export examples\flange.ling --format svg --out out\flange-drawing.svg
lingmo serve [--host 127.0.0.1] [--port 4317]
lingmo mcp
lingmo manual
lingmo capabilities
lingmo examples
```
`--set` 的值按 JSON 解析（数字、布尔、数组、带引号字符串），否则作为普通字符串。

---

## 4. 结果字段与缓存

- `id`：由源码、参数、根文件、依赖哈希和颜色派生的 16 位哈希；相同输入得到相同 `id`。
- `geometryHash`：网格顶点/索引的哈希。
- `timing`：`compileMs`、`evaluateMs`、`extractMs`、`cacheHits`、`cacheMisses`、`evaluatedNodes`（不参与哈希）。`cacheHits` 来自跨构建内容寻址节点缓存。
- `irVersion`：当前为 `2`。
- `params`：每个参数包含 `name`、`value`、`description`、`scope`（以及组件参数的 `component`）；声明了 `:tol` 时额外带 `tolerance`（±，单位 mm）。
- HTTP 模型缓存上限 32，LRU 淘汰。
- 渲染结果不缓存；每次按请求参数重新计算。
