# Ling 2 编译器与增量引擎

从 0.2.0 起，Ling 不再是「边读边执行」的树遍历解释器。源码先被编译成一张**内容寻址的功能图（feature graph IR）**，再由增量求值器执行。  
这张图是引擎的核心产物：它既能被检查，也能被缓存、复用、序列化和增量重算。

```text
Ling source
  → parser (AST + locations)
  → compiler (resolve names, inline components, build DAG, content hash every node)
  → Program IR
  → lazy graph evaluator (Select/Seq/Assert)
  → content-addressed NodeCache
  → Manifold geometry + metrics + mesh
  → PNG / STL / OBJ / HTTP / MCP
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
}
```

每个节点有：
- `loc`：文件/行列，用于诊断；
- `hash`：由节点种类、op 名、排序后的关键字、子节点 hash 和常量值计算的 SHA-256 前 128 位。

节点是纯函数（`Seq` 只携带断言效果）。因此同样的结构一定得到同一个 hash；同一个 hash 的节点可以跨构建、跨会话复用结果。

### 为什么是功能图，而不是字节码栈机

这个领域的核心需求不是通用计算，而是：
- **参数变化时只重算受影响特征**；
- **选择性求值**（`if` 只开路的分支）；
- **可序列化/可检查**的中间表示；
- **按结构哈希做内容寻址缓存**。

功能图直接满足这四点。字节码 VM 可以作为未来的执行后端（例如把 `Op` 节点降为指令、做常量折叠和并行调度），但它不是当前瓶颈。

## 2. 编译器

`src/compiler.rs` 把 AST 编译为 `Program`：

- **符号解析在编译期完成**：未知符号/未知操作/组件参数错误/`use` 路径错误都在编译阶段返回（`phase: "compile"`）。
- **组件内联**：组件调用处直接展开函数体，实参作为绑定节点，默认值在定义处按顺序求值。相同子图可通过 hash 复用。
- **递归组件被拒绝**：`RECURSION_UNSUPPORTED`。功能图是有向无环图；递归需要运行时栈/函数节点，留到后续的通用 VM 层。
- **`use` 是编译期步骤**：当前只接受字符串字面量路径；加载的库 AST 在同一作用域展开，依赖哈希进入模型 `id`。
- **`if` → `Select`**；**断言的顺序由 `Seq` 保证**。块级 `assert` 会被串到最终值前面。
- **死代码消除**：块内不是最后一个、且不被引用的表达式不会进入求值路径；参数/`define` 默认值在编译期只生成节点，真正使用到时才求值。因此 Ling 2 是惰性求值语义。
- **元数据**：名称、颜色、模型作用域参数、组件调用参数、已应用的覆盖、依赖文件，都在编译期收集。

当前静态检查范围：
- ✅ 名字/操作/组件参数/重复关键字/路径/组件递归/参数名覆盖
- ✅ **几何种类推断与检查**：Number/Bool/Str/Vector/Solid/Section/Null/Any；`extrude`/`revolve` 要求截面，`shell`/`slice`/`project` 要求实体，`offset` 要求截面，布尔运算不允许混用实体与截面，`part`/最终结果在编译期拒绝确定的非实体
- ⏳ **长度/角度维度系统**：数值目前仍是 Number；“Length/Angle 的代数与单位检查”是下一步
- ⏳ 向量维度检查、代数数据类型、泛型、用户自定义函数值、闭包作为值：未实现；目前只有参数化组件（编译期内联）

## 3. 求值器

`src/evaluator.rs`：

- 递归求值节点，但**只求值根节点与断言实际可达的部分**；
- 局部 memo（`NodeId → Value`）避免同一构建内的重复计算；
- 全局 `NodeCache` 以节点 hash 为 key：
  - `get` 命中即复用几何（`Value::Solid(Arc<Manifold>)`）；
  - `insert` 使用 LRU，当前容量 8192 个节点；
  - namespace 包含 `lingmo-2|ir2|<kernel version>`，避免跨内核误用。
- `Value` 不再包含解释器专用类型（环境、组件定义），几何使用 `Arc`，因此 `Value` 与 `Engine` 都是 `Send + Sync`；HTTP 线程和 MCP 会话可以共享同一个缓存。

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

- `cargo test`：23 个测试，包含解析、语言、几何、渲染、导出、所有示例、编译器静态错误、几何种类检查、`Engine` 的 `Send+Sync`、以及**参数变化后复用未受影响子图**的增量测试。
- `scripts/mcp-smoke.mjs`：真实 MCP stdio 往返（含 360° 与自定义视角）。
- `scripts/http-smoke.mjs`：真实 HTTP 请求往返，并检查参数变化的缓存命中。

## 6. 仍是路线图的部分（不要误称已完成）

- **完整静态类型/单位系统**：目前已做几何种类检查；Length/Angle 的维度代数、向量维度与泛型仍未完成；
- **字节码/SSA 后端与优化**：常量折叠、公共子表达式消除、并行调度；
- **几何内核 ABI**：当前 builtins 仍直接调用 `manifold3d`；B-rep/STEP 后端需要把几何操作抽象成 Kernel trait；
- **递归组件/一等函数**：目前只有参数化组件内联；
- **持久化缓存**：当前缓存是进程内 LRU；内容寻址格式已经为磁盘缓存/WASM 做好准备。

这些不是「已经做好了」，而是下一阶段明确的工作项。
