# LingMo 路线图与当前状态

更新：v0.50.0

## 当前状态

LingMo 已具备一条可用的 AI 产品建模链路：

- Ling 2 源码 → 功能图 IR → 字节码 VM；
- 编译期符号解析、组件内联、几何种类和 Length/Angle 维度检查；
- OCCT 8.0.2 B-rep 与 Manifold 网格 CSG 双内核；
- 布尔、变换、阵列、倒圆/倒角、抽壳、STEP 读写、多截面 `loft`、折线路径 `sweep`、`hole` 与简化 `thread`/`thread-rod`；
- OCCT 原生 `slice`、截面布尔/变换/倒圆/倒角、round/miter/bevel/square `offset` 与 HLR `project`；
- 运行时标签化 ADT：`datatype` 构造器、`match` 模式匹配、`variant` 访问器；
- 顶层/part 一等函数值/匿名 `lambda`/闭包、直接递归与块内前向引用/互递归：`defun`、`lambda`、`apply`、绑定调用、256 层递归深度上限；
- 按方向/法线/最近点/ID/索引以及语义名称（top/bottom/front/back/left/right 等）选择边面；
- 单点/单轴 `mate` 装配对齐原语（OCCT 与 Manifold）；
- 参数 `:tol` ± 长度公差元数据（模型 `params` 与 IR JSON）；
- `lib/mech.ling` 机械零件库（法兰、阶梯轴、带法兰套筒、隔套、垫圈、六角螺母、键槽轴）；
- 三视图 + 中面剖视工程图 SVG（TOP/FRONT/RIGHT + SECTION A-A、A4 图框、标题栏、尺寸、参数公差表；OCCT 含虚线隐藏线）；
- 无头渲染（三点棚拍光照、程序化环境反射、材质预设与地面投影）、360° 转台、MCP/HTTP/CLI、文字/参考图/照片/视频建模与商业渲染技能、标准组件库；
- v0.41 本地 CG 工作台：示例/源码编辑、Three.js 3D 视口、模型/分件检查、渲染预览；
- v0.41 国产模型接入：DeepSeek、通义千问、智谱 GLM、Kimi/Moonshot 和自定义 OpenAI-compatible 端点，经 `/api/ai/chat` 本地转发；
- v0.42 OBJ 网格资产导入：`import-obj` 支持颜色/材质/名称和 translate/rotate/scale，可与 CAD 分件组成 `scene`；含网格场景不再伪造 B-rep，STEP/SVG 链接自动省略；
- v0.43 GLB 网格资产导入：`import-glb` 支持 glTF 2.0 节点层级、TRS/matrix、Y-up→Z-up 和三角形索引；忽略材质/纹理/UV/骨骼/动画/压缩；
- v0.44 工作台参数面板：读取模型 `param`，修改数值/布尔/字符串/向量后自动带 `params` 重跑；CG 示例提供可调的角色朝向与高度；
- v0.45 GLB 导出：单节点 glTF 2.0 二进制，带法线/逐顶点颜色，Z-up→Y-up，mm 单位写入 extras；CLI/HTTP/MCP/工作台下载统一支持；
- v0.46 GLB 节点拆分：`import-glb :split true` 按节点返回带父级路径的平坦命名分件，`scene` 可展开拆分场景；机器人资产拆成 head/torso/arms/legs；
- v0.47 工作台资产上传：`POST /api/assets` 接受本机 OBJ/GLB base64，写入 `out/uploads/`；UI 把 import 片段插入第一个 `scene` 并重跑；
- v0.48 对象树与选中高亮：分件名中的 `/` 分组为可折叠树；`/mesh` 增加 `partRanges`，点击分件在视口高亮对应网格范围；
- v0.49 选中对象实时变换：对象树选中网格分件后可编辑增量平移/旋转/缩放；`/api/run` 接受 `partTransforms`，进入模型 ID、渲染和导出，但不回写源码；
- v0.50 GLB 材质颜色：读取 primitive 的 `pbrMetallicRoughness.baseColorFactor` 为逐顶点颜色，示例机器人改为多材质分部位上色；显式 `:color` 仍覆盖。

当前不是完整替代 SolidWorks 的高端 CAD，也没有通用雕刻/动画能力。精确/近似边界见 README 的“当前限制”。

## 下一步优先级

0. **CG/游戏工作台**（当前方向）：
   - OBJ 与 GLB 网格资产导入已完成；下一步 FBX/外部 glTF、资产缓存、场景层级；
   - 场景编辑器：参数面板、GLB 平坦节点拆分、名称路径对象树/选中高亮、网格分件实时变换已支持；继续做把变换写回源码、可编辑树形对象树、3D gizmo、实例、相机/灯光、材质分配；
   - 角色相关能力需要单独设计（多边形编辑/雕刻/绑定/动画），不能把参数化 CAD 直接宣传成角色建模；
   - 在国内模型接入上继续增加流式输出、工具调用（MCP）与本地模型适配。
1. **2D 与拓扑**：OCCT 原生 2D hull、自定义拓扑命名、标准螺纹牙型与倒角特征库。
2. **机械特征**：带孔 loft/sweep、曲线/螺旋路径 sweep、完整装配图/多约束求解（已有单点/单轴 `mate`）、工程图与尺寸链（已有带隐藏线/中面剖视的三视图 SVG 和 `:tol` 元数据），补剖面线/GD&T；继续扩充 `mech` 库。
3. **语言**：运行时 ADT 变体/`match`、顶层一等函数值/匿名 `lambda`/闭包、直接递归与块内前向引用/互递归已实现；继续补泛型组件/静态类型参数，并在字节码 VM 上增加常量折叠、公共子表达式消除与并行调度。
4. **产品化**：更多标准组件、装配实例、分件颜色/分件材质 preset 已支持，继续补贴图/UV、草图约束、MCP 会话持久化。
5. **视觉与交付**：剖面线、GD&T 标注与爆炸图，更好的 STEP 互操作和跨平台预构建产物。
6. **Blender 对比基准**：在同一模型/相机/灯光下做像素级对比和耗时测试；当前差距与计划见 [BLENDER.md](BLENDER.md)，完成前不宣称超越。

## 设计约束

- 默认 OCCT 后端优先保证真实 B-rep；暂时做不到的操作返回 `KERNEL_UNSUPPORTED`。
- 网格近似、HLR 投影或 Manifold 委托必须在文档中标明，不能在 UI/API 中伪装成精确 B-rep。
- 新能力必须经过编译器检查、字节码求值、测试、文档和变更日志；缓存命名空间与版本一起升级。
