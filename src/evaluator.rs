use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;

use crate::builtins::{self, Args};
use crate::error::{LingError, Loc};
use crate::ir::{Node, NodeId, NodeKind, Program};
use crate::kernel::Kernel;
use crate::value::Value;

struct CacheInner {
    map: HashMap<String, Value>,
    order: VecDeque<String>,
}

/// Content-addressed cache for evaluated feature-graph nodes.
///
/// The key is the structural hash of a node, so two builds that share an
/// unchanged subtree can reuse its evaluated geometry. The cache is shared by
/// the HTTP server, MCP session and any explicit `Engine` callers.
pub struct NodeCache {
    inner: Mutex<CacheInner>,
    capacity: usize,
    namespace: String,
}

impl NodeCache {
    pub fn new(capacity: usize, namespace: impl Into<String>) -> Self {
        Self {
            inner: Mutex::new(CacheInner {
                map: HashMap::new(),
                order: VecDeque::new(),
            }),
            capacity: capacity.max(1),
            namespace: namespace.into(),
        }
    }

    fn key(&self, node_hash: &str) -> String {
        format!("{}:{}", self.namespace, node_hash)
    }

    pub(crate) fn get(&self, node_hash: &str) -> Option<Value> {
        let key = self.key(node_hash);
        let mut inner = self.inner.lock().unwrap();
        let value = inner.map.get(&key).cloned()?;
        if let Some(pos) = inner.order.iter().position(|k| k == &key) {
            inner.order.remove(pos);
        }
        inner.order.push_back(key);
        Some(value)
    }

    pub(crate) fn insert(&self, node_hash: &str, value: Value) {
        let key = self.key(node_hash);
        let mut inner = self.inner.lock().unwrap();
        if inner.map.contains_key(&key) {
            if let Some(pos) = inner.order.iter().position(|k| k == &key) {
                inner.order.remove(pos);
            }
        }
        inner.map.insert(key.clone(), value);
        inner.order.push_back(key);
        while inner.map.len() > self.capacity {
            if let Some(old) = inner.order.pop_front() {
                inner.map.remove(&old);
            }
        }
    }

    pub fn capacity(&self) -> usize {
        self.capacity
    }
}

pub struct GraphEvaluator<'a> {
    program: &'a Program,
    cache: &'a NodeCache,
    kernel: &'a dyn Kernel,
    local: HashMap<NodeId, Value>,
    params: Vec<Value>,
    depth: usize,
    pub cache_hits: u64,
    pub cache_misses: u64,
    pub evaluated_nodes: u64,
}

const MAX_FUNCTION_DEPTH: usize = 256;

impl<'a> GraphEvaluator<'a> {
    pub fn new(program: &'a Program, cache: &'a NodeCache, kernel: &'a dyn Kernel) -> Self {
        Self::new_with_params(program, cache, kernel, Vec::new(), 0)
    }

    fn new_with_params(
        program: &'a Program,
        cache: &'a NodeCache,
        kernel: &'a dyn Kernel,
        params: Vec<Value>,
        depth: usize,
    ) -> Self {
        Self {
            program,
            cache,
            kernel,
            local: HashMap::new(),
            params,
            depth,
            cache_hits: 0,
            cache_misses: 0,
            evaluated_nodes: 0,
        }
    }

    pub fn eval(&mut self, id: NodeId) -> Result<Value, LingError> {
        if let Some(value) = self.local.get(&id) {
            return Ok(value.clone());
        }
        let node = &self.program.nodes[id.index()];
        if node.cacheable {
            if let Some(value) = self.cache.get(&node.hash) {
                self.cache_hits += 1;
                self.local.insert(id, value.clone());
                return Ok(value);
            }
        }
        self.cache_misses += 1;
        let value = self.eval_node(node)?;
        self.evaluated_nodes += 1;
        self.local.insert(id, value.clone());
        if node.cacheable {
            self.cache.insert(&node.hash, value.clone());
        }
        Ok(value)
    }

    fn call_function(
        &mut self,
        function: usize,
        args: Vec<Value>,
        captures: Vec<Value>,
        loc: &Loc,
    ) -> Result<Value, LingError> {
        let Some(def) = self.program.functions.get(function) else {
            return Err(LingError::new(
                "UNKNOWN_FUNCTION",
                format!("功能图中引用了未知函数 @{function}。"),
            )
            .with_loc(loc.clone()));
        };
        if args.len() != def.params.len() {
            return Err(LingError::new(
                "FUNCTION_ARITY",
                format!(
                    "函数 '{}' 需要 {} 个参数，但收到 {} 个。",
                    def.name,
                    def.params.len(),
                    args.len()
                ),
            )
            .with_loc(loc.clone()));
        }
        if captures.len() != def.capture_count {
            return Err(LingError::new(
                "FUNCTION_ARITY",
                format!(
                    "函数 '{}' 的闭包捕获数量不一致（期望 {}，收到 {}）。",
                    def.name,
                    def.capture_count,
                    captures.len()
                ),
            )
            .with_loc(loc.clone()));
        }
        if self.depth >= MAX_FUNCTION_DEPTH {
            return Err(LingError::new(
                "RECURSION_LIMIT",
                format!("函数调用深度超过上限 {MAX_FUNCTION_DEPTH}，可能存在无限递归。"),
            )
            .with_hint("检查递归基例，或减少函数调用深度。")
            .with_loc(loc.clone()));
        }
        let mut params = args;
        params.extend(captures);
        let mut nested = Self::new_with_params(
            self.program,
            self.cache,
            self.kernel,
            params,
            self.depth + 1,
        );
        let result = nested.eval(def.body);
        self.cache_hits += nested.cache_hits;
        self.cache_misses += nested.cache_misses;
        self.evaluated_nodes += nested.evaluated_nodes;
        result
    }

    fn eval_node(&mut self, node: &Node) -> Result<Value, LingError> {
        match &node.kind {
            NodeKind::Const(value) => Ok(value.clone()),
            NodeKind::Vector(items) => {
                let mut values = Vec::with_capacity(items.len());
                for item in items {
                    values.push(self.eval(*item)?);
                }
                Ok(Value::Vector(values))
            }
            NodeKind::Op { name, pos, kw } => {
                let Some(def) = builtins::resolve(name) else {
                    return Err(LingError::new(
                        "UNKNOWN_OPERATION",
                        format!("功能图中引用了未知操作 '{name}'。"),
                    )
                    .with_loc(node.loc.clone()));
                };
                let mut args_pos = Vec::with_capacity(pos.len());
                for item in pos {
                    args_pos.push(self.eval(*item)?);
                }
                let mut args_kw = HashMap::with_capacity(kw.len());
                for (key, value) in kw {
                    args_kw.insert(key.clone(), self.eval(*value)?);
                }
                builtins::call_builtin(
                    self.kernel,
                    def,
                    Args {
                        pos: args_pos,
                        kw: args_kw,
                    },
                )
                .map_err(|err| err.attach_loc(&node.loc))
            }
            NodeKind::Select { cond, then, else_ } => {
                let condition = self.eval(*cond)?;
                if condition.is_truthy() {
                    self.eval(*then)
                } else if let Some(otherwise) = else_ {
                    self.eval(*otherwise)
                } else {
                    Ok(Value::Null)
                }
            }
            NodeKind::Assert { cond, message } => {
                let condition = self.eval(*cond)?;
                if condition.is_truthy() {
                    return Ok(Value::Bool(true));
                }
                let text = if let Some(message) = message {
                    let message = self.eval(*message)?;
                    match message {
                        Value::Str(s) => s,
                        other => other.describe(),
                    }
                } else {
                    String::new()
                };
                let text = if text.is_empty() {
                    "模型断言失败。".to_string()
                } else {
                    format!("模型断言失败：{text}")
                };
                Err(LingError::new("ASSERTION_FAILED", text)
                    .with_hint("这是模型自检条件没有通过。请调整参数，或查看条件表达式中的约束。")
                    .with_loc(node.loc.clone()))
            }
            NodeKind::Seq { first, second } => {
                self.eval(*first)?;
                self.eval(*second)
            }
            NodeKind::Param(index) => self.params.get(*index).cloned().ok_or_else(|| {
                LingError::new("VM_ERROR", format!("函数参数索引 {index} 超出当前调用帧。"))
                    .with_loc(node.loc.clone())
            }),
            NodeKind::FunctionRef(function) => Ok(Value::Function {
                function: *function,
                captures: Vec::new(),
            }),
            NodeKind::Closure { function, captures } => {
                let mut values = Vec::with_capacity(captures.len());
                for capture in captures {
                    values.push(match capture {
                        Some(source) => self.eval(*source)?,
                        None => Value::Null,
                    });
                }
                Ok(Value::Function {
                    function: *function,
                    captures: values,
                })
            }
            NodeKind::Call { function, args } => {
                let mut values = Vec::with_capacity(args.len());
                for arg in args {
                    values.push(self.eval(*arg)?);
                }
                self.call_function(*function, values, Vec::new(), &node.loc)
            }
            NodeKind::Apply { callee, args } => {
                let callee = self.eval(*callee)?;
                let mut values = Vec::with_capacity(args.len());
                for arg in args {
                    values.push(self.eval(*arg)?);
                }
                match callee {
                    Value::Function { function, captures } => {
                        self.call_function(function, values, captures, &node.loc)
                    }
                    other => Err(LingError::new(
                        "NOT_CALLABLE",
                        format!("值不是可调用函数：{}。", other.describe()),
                    )
                    .with_hint("使用 (apply 函数值 参数...) 调用函数，或传入一个函数名。")
                    .with_loc(node.loc.clone())),
                }
            }
        }
    }
}
