# LingMo 文档

LingMo 的文档按“语言 → 引擎 → 协议 → 产品边界”组织。首次接触建议从 [README](../README.md) 和 [AI 手册](ai-manual.md) 开始。

| 文档 | 内容 |
|---|---|
| [README](../README.md) | 项目概览、快速开始、当前边界 |
| [ai-manual.md](ai-manual.md) | 给 AI agent 的 Ling 速查与建模工作流 |
| [LANGUAGE.md](LANGUAGE.md) | Ling 2 语法、单位、维度、内建操作与限制 |
| [ENGINE.md](ENGINE.md) | 编译器、功能图、字节码 VM、缓存、内核、渲染/导出 |
| [ARCHITECTURE.md](ARCHITECTURE.md) | 模块地图、数据流、协议和工程边界 |
| [PROTOCOL.md](PROTOCOL.md) | HTTP API 与 MCP 工具/资源契约 |
| [MECHANICAL.md](MECHANICAL.md) | `lib/mech.ling` 机械零件库、参数和公差元数据 |
| [ROADMAP.md](ROADMAP.md) | 当前版本状态、下一步优先级和已知边界 |

## 写作约定

- 先一句话说清结论，再展开实现细节。
- 精确路径与近似路径分开写；不要把网格或离散化结果写成 OCCT 精确结果。
- 新增 builtin、Kernel 方法或协议字段时同步更新对应文档、测试和 [CHANGELOG](../CHANGELOG.md)。
- 示例尽量使用仓库内可运行的 `.ling` 文件，命令注明平台和内核差异。

## 文档之外

- [标准组件库](../lib/std.ling)
- [机械零件库](../lib/mech.ling)
- [机械零件库示例](../examples/flange.ling)
- [示例](../examples)
- [CG 工作台与国产模型接入](WORKBENCH.md)
- [LingMo 与 Blender 的诚实差距报告](BLENDER.md)
- [Blender 对照脚本与复现命令](../benchmarks/blender/README.md)
- [文字/参考图/照片/视频建模与商业渲染技能](../skills/product-360-reconstruct/SKILL.md)
- [第三方组件与许可证](../THIRD_PARTY_NOTICES.md)
