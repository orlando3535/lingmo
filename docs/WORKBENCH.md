# LingMo CG 工作台（v0.50.0）

LingMo 现在除了 CLI、MCP 和 HTTP API，还提供一个本地浏览器工作台：

```powershell
.\target\release\lingmo.exe serve --host 127.0.0.1 --port 4317
```

浏览器打开 `http://127.0.0.1:4317/`。工作台参考 Bambu Studio 的布局：左侧项目/源码，中间 3D 视口，右侧模型/渲染/AI 检查器，顶部工具栏和底部状态栏。

## 当前可用

- 示例项目列表：从 `/api/examples` 读取 14 个示例，点击后加载源码并运行；其中 `cg-scene` 演示 OBJ 角色 + 参数化底座，`cg-scene-glb` 演示 `:split true` 的 GLB 角色对象 + 参数化底座。
- Ling 源码编辑：可编辑完整 `.ling` 文件，`Ctrl+Enter` 或“运行”按钮构建模型。
- 本地资产上传：点击“导入资产”选择 `.glb`/`.obj`；上传到 `out/uploads/` 后自动把 import 片段插入第一个 `scene` 并重跑。服务端要求 `X-LingMo-UI: 1` 头，单文件上限 32 MB，文件名会被清洗；源码没有 `scene` 时片段复制到剪贴板。
- 3D 视口：Three.js 轨道控制、ISO/前/顶/右视图、网格、边线、转台旋转、选中分件颜色（逐顶点颜色）。
- 网格资产：`import-obj` / `import-glb` 导入 OBJ/GLB 角色/道具，可与 `paint` 的 CAD 分件组成 `scene`；GLB 支持节点层级、TRS/matrix 变换和 baseColorFactor 逐顶点颜色（`:color` 可覆盖）；`:split true` 按节点生成带父级路径的命名分件，`scene` 会展开这些分件；界面分件列表显示名称、颜色、材质和 `CAD 实体` / `网格资产` 类型。当前仍是平坦列表，不是可编辑树形层级。
- 参数面板：列出模型 `param`；修改数值/布尔/字符串/向量后自动带 `params` 重跑。`cg-scene` / `cg-scene-glb` 的 `robot-turn`、`robot-z` 可实时调整角色朝向和高度。当前是参数编辑，不是 3D 变换 gizmo。
- 导出：模型检查器底部下载 STL / OBJ / GLB；B-rep 场景另可导出 STEP / SVG。GLB 保留法线和逐顶点颜色，Z-up→Y-up，坐标写 mm（`asset.extras.units=mm`），不导出材质 preset/UV/骨骼。导出的 GLB 已用 Blender 5.3.1 重新导入验证（1 个网格对象、268 个三角面）。
- 对象树与选中高亮：分件名中的 `/`（如 `robot/head`）会显示为可折叠树；点击分件行高亮对应网格范围（来自 `/api/model/<id>/mesh` 的 `partRanges`）。当前是命名路径分组和高亮，不是可编辑的引擎层级。
- 选中对象实时变换：选中网格分件后可编辑增量平移、XYZ 旋转（度）、缩放；`/api/run` 接收 `partTransforms`，重新渲染/导出并改变模型 ID。变换是实时覆盖，不写回 Ling 源码；CAD 实体暂不支持页面变换。
- 模型检查器：体积、表面积、三角面数、分件数量/颜色/材质、警告、包围盒。
- 渲染面板：材质、环境、颜色、背景、地面阴影、背景渐变、宽高；可导出单帧 PNG 或 360° 转台拼图，预览直接显示在右栏。
- AI 助手：支持 DeepSeek、通义千问（DashScope 兼容模式）、智谱 GLM、Kimi/Moonshot 和自定义 OpenAI-compatible 端点；由本地 `/api/ai/chat` 转发，生成 Ling 源码后可自动运行。
- 文件安全：UI 资源由二进制内嵌，不依赖外部 CDN；AI Key 由浏览器 localStorage 保存，使用共享电脑时请自行清理；上传资产写入 `out/uploads/`，扩展名限制为 `.glb`/`.obj` 并校验工作台请求头。

![CG 场景：OBJ 角色 + 参数化底座](assets/workbench-cg.png)

![CG 场景：GLB 角色 + 参数化底座](assets/workbench-glb.png)

![参数面板：调整 GLB 角色朝向](assets/workbench-params.png)

![导入本地 GLB 资产并插入 scene](assets/workbench-upload.png)

![对象树与选中高亮](assets/workbench-selection.png)

![选中对象实时变换](assets/workbench-transform.png)

## 国产模型

工作台预设：

| 供应商 | Base URL | 默认模型 |
|---|---|---|
| DeepSeek | `https://api.deepseek.com` | `deepseek-chat` |
| 通义千问 | `https://dashscope.aliyuncs.com/compatible-mode/v1` | `qwen-plus` |
| 智谱 GLM | `https://open.bigmodel.cn/api/paas/v4` | `glm-4-plus` |
| Kimi / Moonshot | `https://api.moonshot.cn/v1` | `moonshot-v1-8k` |
| 自定义 | 任意 `http(s)://` OpenAI-compatible Base URL | 自定义 |

说明：

- AI 面板会把 `docs/ai-manual.md` 作为系统提示的一部分，要求模型只输出可运行的 Ling 2 源码。
- 代理接口只接受 OpenAI-compatible 的 `/chat/completions` 请求；密钥不会写入仓库或日志。
- 当前没有内置模型凭据，测试使用本地 mock 和真实的 401 错误路径验证；实际生成质量取决于所选模型和提示词。

## 与 CG/游戏目标的距离

当前工作台优先解决“AI 操作参数化建模引擎”的可用性；它还没有达到 Blender 的通用 CG 能力：

- 还没有从零建模人物/雕刻/绑定/动画/毛发/布料/模拟；人物可以作为 OBJ 资产导入，但不是由 Ling 参数化生成；
- 已支持 OBJ/GLB 网格导入导出、GLB 节点拆分、名称路径对象树、选中高亮和网格分件实时变换；但还没有 FBX/外部 glTF、3D 变换 gizmo、把页面变换写回源码、可编辑树形层级和资产引用；
- 还没有蒙皮、骨骼、UV 编辑、节点材质和纹理；
- 现在的“场景”是 Ling 的 `paint`/`import-obj`/`scene` 渲染分件，不是完整的 CG 场景图。

这些是下一阶段的工作，不应把当前工作台宣传成完整 CG 套件。详见 `docs/ROADMAP.md`。
