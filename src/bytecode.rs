use std::collections::HashMap;

use crate::builtins::{self, Args};
use crate::error::{LingError, Loc};
use crate::evaluator::NodeCache;
use crate::ir::{NodeId, NodeKind, Program};
use crate::kernel::Kernel;
use crate::value::Value;

#[derive(Clone)]
enum Instr {
    PushConst(Value),
    CallNode(NodeId),
    MakeVector(usize),
    CallBuiltin {
        name: String,
        pos_count: usize,
        kw_names: Vec<String>,
    },
    PushParam(usize),
    PushFunction(usize),
    MakeClosure {
        function: usize,
        capture_count: usize,
    },
    CallUser {
        function: usize,
        argc: usize,
    },
    ApplyUser {
        argc: usize,
    },
    JumpIfFalse(usize),
    PushBool(bool),
    PushNull,
    Pop,
    Return,
    Fail {
        with_message: bool,
    },
}

struct Frame {
    node: NodeId,
    return_pc: usize,
}

/// A bytecode VM for the feature-graph IR.
///
/// Each IR node compiles to a small instruction block. Shared nodes become
/// subroutine calls and are memoized by the same content-addressed cache as
/// the tree evaluator, so lazy `if`/`assert` behavior and incremental reuse
/// stay unchanged.
pub struct BytecodeEvaluator<'a> {
    program: &'a Program,
    cache: &'a NodeCache,
    kernel: &'a dyn Kernel,
    code: Vec<Instr>,
    entries: Vec<usize>,
    local: HashMap<NodeId, Value>,
    params: Vec<Value>,
    depth: usize,
    stack: Vec<Value>,
    frames: Vec<Frame>,
    pub cache_hits: u64,
    pub cache_misses: u64,
    pub evaluated_nodes: u64,
}

const MAX_FUNCTION_DEPTH: usize = 256;

impl<'a> BytecodeEvaluator<'a> {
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
        let (code, entries) = compile(program);
        Self {
            program,
            cache,
            kernel,
            code,
            entries,
            local: HashMap::new(),
            params,
            depth,
            stack: Vec::new(),
            frames: Vec::new(),
            cache_hits: 0,
            cache_misses: 0,
            evaluated_nodes: 0,
        }
    }

    pub fn eval(&mut self, id: NodeId) -> Result<Value, LingError> {
        self.stack.clear();
        self.frames.clear();
        if let Some(value) = self.check_cache(id) {
            return Ok(value);
        }
        self.frames.push(Frame {
            node: id,
            return_pc: usize::MAX,
        });
        let mut pc = self.entries[id.index()];
        loop {
            let instruction = self.code[pc].clone();
            pc += 1;
            match instruction {
                Instr::PushConst(value) => self.stack.push(value),
                Instr::CallNode(child) => {
                    if let Some(value) = self.check_cache(child) {
                        self.stack.push(value);
                    } else {
                        self.frames.push(Frame {
                            node: child,
                            return_pc: pc,
                        });
                        pc = self.entries[child.index()];
                    }
                }
                Instr::MakeVector(count) => {
                    if self.stack.len() < count {
                        return Err(vm_error("向量指令缺少操作数。"));
                    }
                    let start = self.stack.len() - count;
                    let items = self.stack.split_off(start);
                    self.stack.push(Value::Vector(items));
                }
                Instr::PushParam(index) => {
                    let value = self.params.get(index).cloned().ok_or_else(|| {
                        vm_error(&format!("函数参数索引 {index} 超出当前调用帧。"))
                    })?;
                    self.stack.push(value);
                }
                Instr::PushFunction(function) => {
                    self.stack.push(Value::Function {
                        function,
                        captures: Vec::new(),
                    });
                }
                Instr::MakeClosure {
                    function,
                    capture_count,
                } => {
                    let captures = self.pop_args(capture_count)?;
                    self.stack.push(Value::Function { function, captures });
                }
                Instr::CallUser { function, argc } => {
                    let args = self.pop_args(argc)?;
                    let loc = self.current_loc()?;
                    let value = self.call_function(function, args, Vec::new(), &loc)?;
                    self.stack.push(value);
                }
                Instr::ApplyUser { argc } => {
                    let args = self.pop_args(argc)?;
                    let loc = self.current_loc()?;
                    let callee = self.pop_value()?;
                    let value = match callee {
                        Value::Function { function, captures } => {
                            self.call_function(function, args, captures, &loc)?
                        }
                        other => {
                            return Err(LingError::new(
                                "NOT_CALLABLE",
                                format!("值不是可调用函数：{}。", other.describe()),
                            )
                            .with_hint("使用 (apply 函数值 参数...) 调用函数，或传入一个函数名。")
                            .with_loc(loc))
                        }
                    };
                    self.stack.push(value);
                }
                Instr::CallBuiltin {
                    name,
                    pos_count,
                    kw_names,
                } => {
                    let loc = self.current_loc()?;
                    let Some(def) = builtins::resolve(&name) else {
                        return Err(LingError::new(
                            "UNKNOWN_OPERATION",
                            format!("功能图中引用了未知操作 '{name}'。"),
                        )
                        .with_loc(loc));
                    };
                    let mut kw_values = Vec::with_capacity(kw_names.len());
                    for _ in 0..kw_names.len() {
                        kw_values.push(self.pop_value()?);
                    }
                    kw_values.reverse();
                    let mut kw = HashMap::with_capacity(kw_names.len());
                    for (key, value) in kw_names.into_iter().zip(kw_values) {
                        kw.insert(key, value);
                    }
                    let mut pos_values = Vec::with_capacity(pos_count);
                    for _ in 0..pos_count {
                        pos_values.push(self.pop_value()?);
                    }
                    pos_values.reverse();
                    let value = builtins::call_builtin(
                        self.kernel,
                        def,
                        Args {
                            pos: pos_values,
                            kw,
                        },
                    )
                    .map_err(|err| err.attach_loc(&loc))?;
                    self.stack.push(value);
                }
                Instr::JumpIfFalse(target) => {
                    let condition = self.pop_value()?;
                    if !condition.is_truthy() {
                        pc = target;
                    }
                }
                Instr::PushBool(value) => self.stack.push(Value::Bool(value)),
                Instr::PushNull => self.stack.push(Value::Null),
                Instr::Pop => {
                    self.pop_value()?;
                }
                Instr::Return => {
                    let frame = self
                        .frames
                        .pop()
                        .ok_or_else(|| vm_error("返回指令没有调用帧。"))?;
                    let value = self.pop_value()?;
                    let node = self.program.node(frame.node);
                    self.local.insert(frame.node, value.clone());
                    if node.cacheable {
                        self.cache.insert(&node.hash, value.clone());
                    }
                    self.evaluated_nodes += 1;
                    if self.frames.is_empty() {
                        return Ok(value);
                    }
                    self.stack.push(value);
                    pc = frame.return_pc;
                }
                Instr::Fail { with_message } => {
                    let detail = if with_message {
                        match self.pop_value()? {
                            Value::Str(text) => text,
                            other => other.describe(),
                        }
                    } else {
                        String::new()
                    };
                    let loc = self.current_loc()?;
                    let message = if detail.is_empty() {
                        "模型断言失败。".to_string()
                    } else {
                        format!("模型断言失败：{detail}")
                    };
                    return Err(LingError::new("ASSERTION_FAILED", message)
                        .with_hint(
                            "这是模型自检条件没有通过。请调整参数，或查看条件表达式中的约束。",
                        )
                        .with_loc(loc));
                }
            }
        }
    }

    fn check_cache(&mut self, id: NodeId) -> Option<Value> {
        if let Some(value) = self.local.get(&id) {
            return Some(value.clone());
        }
        let node = self.program.node(id);
        if node.cacheable {
            if let Some(value) = self.cache.get(&node.hash) {
                self.cache_hits += 1;
                self.local.insert(id, value.clone());
                return Some(value);
            }
        }
        self.cache_misses += 1;
        None
    }

    fn pop_args(&mut self, count: usize) -> Result<Vec<Value>, LingError> {
        if self.stack.len() < count {
            return Err(vm_error("函数调用缺少参数。"));
        }
        let start = self.stack.len() - count;
        Ok(self.stack.split_off(start))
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
        let mut nested = BytecodeEvaluator::new_with_params(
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

    fn pop_value(&mut self) -> Result<Value, LingError> {
        self.stack
            .pop()
            .ok_or_else(|| vm_error("字节码操作数栈下溢。"))
    }

    fn current_loc(&self) -> Result<Loc, LingError> {
        self.frames
            .last()
            .map(|frame| self.program.node(frame.node).loc.clone())
            .ok_or_else(|| vm_error("字节码指令没有调用帧。"))
    }
}

fn vm_error(message: &str) -> LingError {
    LingError::new("VM_ERROR", message)
}

fn compile(program: &Program) -> (Vec<Instr>, Vec<usize>) {
    let mut code = Vec::new();
    let mut entries = vec![0usize; program.nodes.len()];
    for (index, node) in program.nodes.iter().enumerate() {
        entries[index] = code.len();
        match &node.kind {
            NodeKind::Const(value) => {
                code.push(Instr::PushConst(value.clone()));
                code.push(Instr::Return);
            }
            NodeKind::Vector(items) => {
                for item in items {
                    code.push(Instr::CallNode(*item));
                }
                code.push(Instr::MakeVector(items.len()));
                code.push(Instr::Return);
            }
            NodeKind::Op { name, pos, kw } => {
                for item in pos {
                    code.push(Instr::CallNode(*item));
                }
                for (_, value) in kw {
                    code.push(Instr::CallNode(*value));
                }
                code.push(Instr::CallBuiltin {
                    name: name.clone(),
                    pos_count: pos.len(),
                    kw_names: kw.iter().map(|(key, _)| key.clone()).collect(),
                });
                code.push(Instr::Return);
            }
            NodeKind::Select { cond, then, else_ } => {
                code.push(Instr::CallNode(*cond));
                let jump = code.len();
                code.push(Instr::JumpIfFalse(0));
                code.push(Instr::CallNode(*then));
                code.push(Instr::Return);
                let else_pc = code.len();
                patch_jump(&mut code[jump], else_pc);
                if let Some(else_node) = else_ {
                    code.push(Instr::CallNode(*else_node));
                } else {
                    code.push(Instr::PushNull);
                }
                code.push(Instr::Return);
            }
            NodeKind::Assert { cond, message } => {
                code.push(Instr::CallNode(*cond));
                let jump = code.len();
                code.push(Instr::JumpIfFalse(0));
                code.push(Instr::PushBool(true));
                code.push(Instr::Return);
                let failure = code.len();
                patch_jump(&mut code[jump], failure);
                if let Some(message_node) = message {
                    code.push(Instr::CallNode(*message_node));
                    code.push(Instr::Fail { with_message: true });
                } else {
                    code.push(Instr::Fail {
                        with_message: false,
                    });
                }
            }
            NodeKind::Seq { first, second } => {
                code.push(Instr::CallNode(*first));
                code.push(Instr::Pop);
                code.push(Instr::CallNode(*second));
                code.push(Instr::Return);
            }
            NodeKind::Param(index) => {
                code.push(Instr::PushParam(*index));
                code.push(Instr::Return);
            }
            NodeKind::FunctionRef(function) => {
                code.push(Instr::PushFunction(*function));
                code.push(Instr::Return);
            }
            NodeKind::Closure { function, captures } => {
                for capture in captures {
                    match capture {
                        Some(source) => code.push(Instr::CallNode(*source)),
                        None => code.push(Instr::PushNull),
                    }
                }
                code.push(Instr::MakeClosure {
                    function: *function,
                    capture_count: captures.len(),
                });
                code.push(Instr::Return);
            }
            NodeKind::Call { function, args } => {
                for arg in args {
                    code.push(Instr::CallNode(*arg));
                }
                code.push(Instr::CallUser {
                    function: *function,
                    argc: args.len(),
                });
                code.push(Instr::Return);
            }
            NodeKind::Apply { callee, args } => {
                code.push(Instr::CallNode(*callee));
                for arg in args {
                    code.push(Instr::CallNode(*arg));
                }
                code.push(Instr::ApplyUser { argc: args.len() });
                code.push(Instr::Return);
            }
        }
    }
    (code, entries)
}

fn patch_jump(instruction: &mut Instr, target: usize) {
    let Instr::JumpIfFalse(slot) = instruction else {
        unreachable!("jump patch target is not a conditional jump");
    };
    *slot = target;
}
