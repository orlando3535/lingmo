# 安全策略

## 支持版本

安全修复目前面向最新的 0.50.x 版本；更早的版本不保证获得补丁。

## 报告漏洞

请不要通过公开 Issue 报告安全问题。请使用 GitHub 仓库的 **Report a vulnerability**（私有漏洞报告）功能，或通过仓库维护者的 GitHub 联系方式私下联系。

报告中请尽量包含：

- 受影响的版本、操作系统、内核（OCCT/Manifold）和构建方式；
- 最小复现步骤或 `.ling` 文件；
- 影响范围（例如本地文件读写、任意代码执行、拒绝服务、MCP/HTTP 权限绕过）；
- 如果适用，修复建议。

我们会在确认后尽快回复，并在修复发布后致谢；是否公开细节由维护者与报告者协商。

## 范围

重点关注：

- `.ling` 源码、库加载和 `use` 路径是否越过允许目录；
- `lingmo serve` 与 MCP 服务的输入校验、导出路径限制和资源耗尽；
- 本地 CG 工作台、`/api/ai/chat` 代理的 URL/密钥处理、用户模型的网络请求与跨站访问风险；
- STEP/STL/OBJ/GLB 解析器（含 `import-obj`/`import-glb` 网格资产、GLB material/baseColorFactor 解析）、`POST /api/assets` 本地文件上传（文件名清洗、32 MB 上限、`.glb`/`.obj` 白名单、`X-LingMo-UI` 头校验）、`partTransforms` 对网格顶点的变换/缩放输入校验、几何内核调用和渲染输入触发的崩溃；
- 依赖（OCCT、Manifold、cadrum、Rust crates）中的已知漏洞。

一般的建模错误、精度限制或性能问题请使用普通 Issue，不属于安全漏洞。
