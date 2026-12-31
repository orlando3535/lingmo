# 贡献指南

感谢你愿意参与 LingMo。LingMo 是一个面向 AI agent 的产品建模引擎，核心目标是把几何、语言、错误反馈和工具协议做成 AI 可以可靠调用的一套基础设施。

## 开始之前

- 先读 [README](README.md)、[架构说明](docs/ARCHITECTURE.md)、[引擎设计](docs/ENGINE.md) 和 [语言规范](docs/LANGUAGE.md)。
- 涉及几何内核的改动，先确认它属于 `Kernel` trait 还是某个后端实现。不要在 builtins 或语言层直接依赖 `manifold3d` 或 OCCT。
- 涉及精度的改动必须区分**精确**和**近似**：不能用网格/离散化结果冒充 OCCT 精确结果。暂时做不到的操作应返回明确的 `KERNEL_UNSUPPORTED`，或者把近似边界写进文档和测试。

## 开发环境

要求：

- Rust 1.85+
- CMake 和一个 C++ 编译器（构建 Manifold；首次构建 OCCT 时也需要）
- 默认 feature 会下载匹配平台的预构建 OCCT 8.0.2，并在首次构建时编译 vendored HLR 源码
- 离线或只开发网格内核时，使用 `--no-default-features`

常用命令：

```bash
cargo fmt --check
cargo test --all-targets
cargo test --all-targets --no-default-features
```

Windows GNU 工具链请使用 MSYS2 UCRT64；仓库 `.cargo/config.toml` 默认串行构建/链接，避免 OCCT 静态库导致链接器内存不足。详细的 Windows 安装步骤见 README。

## 修改流程

1. 从 `main` 创建分支，或 fork 仓库。
2. 先打开 Issue 讨论较大的行为/API 变化；小型 bugfix 可以直接提 PR。
3. 修改时同时补测试、文档和 `CHANGELOG.md`。如果改变版本号，请同步更新模型哈希命名空间和文档里的版本示例。
4. 本地运行格式化和测试。
5. 提交 PR，说明行为变化、测试结果、内核影响和已知限制。

## 代码约定

- **Kernel 边界**：所有几何操作走 `src/kernel.rs` 的 `Kernel` trait；语言/IR/HTTP/MCP 不直接感知具体几何库。
- **错误是接口**：使用稳定的错误 `code`、中文 `message`、可执行 `hint` 和位置；不要用 panic 处理用户输入。
- **新 builtin 清单**：内置元数据、参数校验、编译器几何种类/维度推断、文档、至少一个正向测试和一个错误测试。
- **缓存语义**：节点求值必须保持 `if` 惰性、`assert` 有序和结构哈希缓存；修改 `BytecodeEvaluator`/`GraphEvaluator` 后运行字节码对照测试。
- **OCCT 原生 2D/机械特征**：B-rep 截面、HLR 投影、倒圆/倒角、offset、loft/sweep、hole/thread 必须明确哪些路径是原生、哪些仍委托 Manifold，并更新 README 的“当前限制”。
- **`vendor/cadrum`**：只做 LingMo 需要的、可解释的最小补丁；改动后运行 OCCT 测试并在 `CHANGELOG.md`/文档说明原因。

## 报告问题

- 缺陷：使用 [GitHub Issues](https://github.com/orlando3535/lingmo/issues)，请附上复现用 `.ling` 源码、运行命令、平台、内核和 `lingmo --version`。
- 安全问题：不要公开提交 Issue，按 [SECURITY.md](SECURITY.md) 私下报告。
- 行为准则问题：按 [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md) 处理。

## 许可证

贡献即表示你同意按项目的 MIT 许可证授权你的贡献。第三方内核和依赖的许可见 [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) 与 `licenses/`。
