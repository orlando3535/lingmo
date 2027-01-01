use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use crate::builtins;
use crate::dimension::{self, NumberUnit};
use crate::error::{suggest, LingError, Loc};
use crate::ir::{
    node_hash, ComponentCallBinding, FunctionDef, Node, NodeId, NodeKind, ParamBinding, Program,
    Type,
};
use crate::loader::Loader;
use crate::parser::{head_symbol, Node as AstNode, NodeKind as AstKind};
use crate::value::Value;

type ScopeRef = Rc<RefCell<Scope>>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ScopeKind {
    Root,
    Part,
    Component,
    Function,
}

#[derive(Clone)]
enum Binding {
    Value(NodeId),
    Component(Rc<ComponentDef>),
}

struct Scope {
    vars: HashMap<String, Binding>,
    parent: Option<ScopeRef>,
    kind: ScopeKind,
    /// Lexical function-frame ID; child scopes inherit it and a new function
    /// body gets a fresh ID. Used to identify values that a closure must capture.
    frame_id: usize,
}

fn new_scope_with_frame(parent: Option<ScopeRef>, kind: ScopeKind, frame_id: usize) -> ScopeRef {
    Rc::new(RefCell::new(Scope {
        vars: HashMap::new(),
        parent,
        kind,
        frame_id,
    }))
}

fn new_scope(parent: Option<ScopeRef>, kind: ScopeKind) -> ScopeRef {
    let frame_id = parent
        .as_ref()
        .map(|scope| scope.borrow().frame_id)
        .unwrap_or(0);
    new_scope_with_frame(parent, kind, frame_id)
}

fn scope_define(scope: &ScopeRef, name: impl Into<String>, binding: Binding) {
    scope.borrow_mut().vars.insert(name.into(), binding);
}

fn scope_lookup(scope: &ScopeRef, name: &str) -> Option<Binding> {
    let mut cursor = Some(scope.clone());
    while let Some(current) = cursor {
        let borrowed = current.borrow();
        if let Some(binding) = borrowed.vars.get(name) {
            return Some(binding.clone());
        }
        cursor = borrowed.parent.clone();
    }
    None
}

fn scope_names(scope: &ScopeRef) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let mut cursor = Some(scope.clone());
    while let Some(current) = cursor {
        let borrowed = current.borrow();
        for name in borrowed.vars.keys() {
            if seen.insert(name.clone()) {
                out.push(name.clone());
            }
        }
        cursor = borrowed.parent.clone();
    }
    out
}

struct ComponentDef {
    name: String,
    params: Vec<CompParam>,
    body: Vec<AstNode>,
    closure: ScopeRef,
    file: Option<PathBuf>,
    loc: Loc,
}

#[derive(Clone)]
struct CompParam {
    name: String,
    default: AstNode,
    description: String,
    tolerance: Option<f64>,
    loc: Loc,
}

struct CompiledArgs {
    pos: Vec<NodeId>,
    kw: Vec<(String, NodeId)>,
    /// Whether each positional argument was written as a numeric literal.
    pos_literals: Vec<bool>,
    /// Whether each keyword argument's value was written as a numeric literal.
    kw_literals: Vec<bool>,
}

struct CompileState {
    params: Vec<ParamBinding>,
    component_calls: Vec<ComponentCallBinding>,
    name: Option<String>,
    color: Option<NodeId>,
    applied_overrides: HashSet<String>,
}

impl CompileState {
    fn new() -> Self {
        Self {
            params: Vec::new(),
            component_calls: Vec::new(),
            name: None,
            color: None,
            applied_overrides: HashSet::new(),
        }
    }
}

struct BlockResult {
    value: Option<NodeId>,
    asserts: Vec<NodeId>,
}

pub struct Compiler<'a> {
    loader: &'a mut Loader,
    nodes: Vec<Node>,
    hashes: Vec<String>,
    types: Vec<Type>,
    state: CompileState,
    overrides: HashMap<String, Value>,
    file_stack: Vec<PathBuf>,
    component_stack: Vec<Rc<ComponentDef>>,
    /// ADT constructors declared by `datatype`, mapped to their field count.
    constructors: HashMap<String, usize>,
    /// First-class top-level functions and their compiled bodies.
    functions: Vec<FunctionDef>,
    function_names: HashMap<String, usize>,
    /// Function IDs whose bodies have actually been compiled.
    compiled_functions: HashSet<usize>,
    /// Next lexical function-frame ID used when compiling a defun/lambda body.
    next_frame_id: usize,
}

impl<'a> Compiler<'a> {
    pub fn compile(
        forms: &[AstNode],
        root_file: &Path,
        loader: &'a mut Loader,
        overrides: HashMap<String, Value>,
    ) -> Result<Program, LingError> {
        let mut compiler = Self {
            loader,
            nodes: Vec::new(),
            hashes: Vec::new(),
            types: Vec::new(),
            state: CompileState::new(),
            overrides,
            file_stack: Vec::new(),
            component_stack: Vec::new(),
            constructors: HashMap::new(),
            functions: Vec::new(),
            function_names: HashMap::new(),
            compiled_functions: HashSet::new(),
            next_frame_id: 0,
        };
        compiler.file_stack.push(root_file.to_path_buf());
        let root_scope = new_scope(None, ScopeKind::Root);
        let result = compiler.compile_block(forms, &root_scope, false);
        let block = result?;
        compiler.file_stack.pop();
        let root = block
            .value
            .map(|value| compiler.wrap_asserts(value, &block.asserts));
        if let Some(root) = root {
            let ty = compiler.type_of(root);
            if !matches!(ty, Type::Solid | Type::Any) {
                let loc = compiler.nodes[root.index()].loc.clone();
                return Err(LingError::new(
                    "NOT_A_SOLID",
                    format!(
                        "最终结果必须是三维实体，但编译期推断为{}。",
                        ty.describe()
                    ),
                )
                .with_hint("二维截面请先用 extrude 或 revolve 变成实体；最后一行应是 box、union、subtract 等返回实体的表达式。")
                .with_loc(loc));
            }
        }
        let dependencies = compiler.loader.used_files();
        let mut program = Program {
            nodes: compiler.nodes,
            root,
            params: compiler.state.params,
            component_calls: compiler.state.component_calls,
            functions: compiler.functions,
            name: compiler.state.name,
            color: compiler.state.color,
            dependencies,
            applied_overrides: compiler.state.applied_overrides,
        };
        dimension::infer_program(&mut program)?;
        Ok(program)
    }

    fn current_file(&self) -> Option<PathBuf> {
        self.file_stack.last().cloned()
    }

    fn kind_cacheable(&self, kind: &NodeKind) -> bool {
        let child_cacheable = |id: &NodeId| {
            self.nodes
                .get(id.index())
                .map(|node| node.cacheable)
                .unwrap_or(true)
        };
        match kind {
            NodeKind::Const(value) => !matches!(
                value,
                Value::Function { .. } | Value::Painted(_) | Value::Scene(_)
            ),
            NodeKind::Param(_)
            | NodeKind::FunctionRef(_)
            | NodeKind::Closure { .. }
            | NodeKind::Call { .. }
            | NodeKind::Apply { .. } => false,
            NodeKind::Vector(items) => items.iter().all(child_cacheable),
            NodeKind::Op { pos, kw, .. } => {
                pos.iter().all(child_cacheable) && kw.iter().all(|(_, id)| child_cacheable(id))
            }
            NodeKind::Select { cond, then, else_ } => {
                child_cacheable(cond)
                    && child_cacheable(then)
                    && else_.as_ref().map(child_cacheable).unwrap_or(true)
            }
            NodeKind::Assert { cond, message } => {
                child_cacheable(cond) && message.as_ref().map(child_cacheable).unwrap_or(true)
            }
            NodeKind::Seq { first, second } => child_cacheable(first) && child_cacheable(second),
        }
    }

    fn add_node(&mut self, kind: NodeKind, loc: &Loc) -> NodeId {
        let ty = self.infer_type(&kind);
        let hash = node_hash(&kind, &self.hashes);
        let cacheable = self.kind_cacheable(&kind);
        let id = NodeId(self.nodes.len() as u32);
        self.nodes.push(Node {
            kind,
            loc: loc.clone(),
            hash: hash.clone(),
            cacheable,
            ty,
            dim: dimension::Dim::None,
            unit: None,
            arg_literals: Vec::new(),
        });
        self.hashes.push(hash);
        self.types.push(ty);
        id
    }

    fn type_of(&self, id: NodeId) -> Type {
        self.types.get(id.index()).copied().unwrap_or(Type::Any)
    }

    fn require_geometry(
        &self,
        id: NodeId,
        expected: Option<Type>,
        op: &str,
        _loc: &Loc,
    ) -> Result<(), LingError> {
        let ty = self.type_of(id);
        if ty == Type::Any {
            return Ok(());
        }
        let ok = match expected {
            Some(expected) => ty == expected,
            None => matches!(ty, Type::Solid | Type::Section),
        };
        if ok {
            return Ok(());
        }
        let expected_text = expected.map(Type::describe).unwrap_or("二维截面或三维实体");
        Err(LingError::new(
            "TYPE_ERROR",
            format!(
                "{op} 的几何参数类型不对：需要{expected_text}，但编译期推断为{}。",
                ty.describe()
            ),
        )
        .with_hint("请检查参数；二维截面需要先 extrude/revolve 才能当实体使用。")
        .with_loc(self.nodes[id.index()].loc.clone()))
    }

    fn require_same_geometry(&self, ids: &[NodeId], op: &str, loc: &Loc) -> Result<(), LingError> {
        let mut seen: Option<Type> = None;
        for id in ids {
            let ty = self.type_of(*id);
            match ty {
                Type::Any => {}
                Type::Solid | Type::Section => {
                    if let Some(previous) = seen {
                        if previous != ty {
                            return Err(LingError::new(
                                "TYPE_ERROR",
                                format!("{op} 不能混用三维实体和二维截面。"),
                            )
                            .with_hint("对二维截面使用二维布尔运算，对三维实体使用三维布尔运算，类型必须一致。")
                            .with_loc(loc.clone()));
                        }
                    } else {
                        seen = Some(ty);
                    }
                }
                _ => {
                    return Err(LingError::new(
                        "TYPE_ERROR",
                        format!("{op} 不接受{}作为几何参数。", ty.describe()),
                    )
                    .with_hint("几何参数必须是 box/cylinder/extrude 等返回的实体或截面。")
                    .with_loc(self.nodes[id.index()].loc.clone()));
                }
            }
        }
        Ok(())
    }

    fn check_builtin_args(
        &self,
        name: &str,
        args: &CompiledArgs,
        loc: &Loc,
    ) -> Result<(), LingError> {
        match name {
            "extrude" | "revolve" => {
                if let Some(id) = args.pos.first() {
                    self.require_geometry(*id, Some(Type::Section), name, loc)?;
                }
            }
            "loft" => {
                for id in &args.pos {
                    self.require_geometry(*id, Some(Type::Section), name, loc)?;
                }
            }
            "sweep" => {
                if let Some(id) = args.pos.first() {
                    self.require_geometry(*id, Some(Type::Section), name, loc)?;
                }
            }
            "shell" | "slice" | "project" | "hole" | "thread" | "mate" | "edge-ids"
            | "face-ids" => {
                if let Some(id) = args.pos.first() {
                    self.require_geometry(*id, Some(Type::Solid), name, loc)?;
                }
            }
            "offset" => {
                if let Some(id) = args.pos.first() {
                    self.require_geometry(*id, Some(Type::Section), name, loc)?;
                }
            }
            "fillet" | "chamfer" | "pattern" | "ring" => {
                if let Some(id) = args.pos.first() {
                    self.require_geometry(*id, None, name, loc)?;
                }
            }
            "union" | "subtract" | "difference" | "cut" | "intersect" | "intersection" | "hull" => {
                self.require_same_geometry(&args.pos, name, loc)?;
            }
            "move" | "rotate" | "scale" | "mirror" => {
                if !args.pos.is_empty()
                    && !args.pos.iter().any(|id| {
                        matches!(self.type_of(*id), Type::Solid | Type::Section | Type::Any)
                    })
                {
                    return Err(LingError::new(
                        "TYPE_ERROR",
                        format!("{name} 缺少三维实体或二维截面参数。"),
                    )
                    .with_hint("例如 (move [10 0 0] (box [20 20 20]))。")
                    .with_loc(loc.clone()));
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn infer_type(&self, kind: &NodeKind) -> Type {
        match kind {
            NodeKind::Const(value) => match value {
                Value::Number(_) => Type::Number,
                Value::Bool(_) => Type::Bool,
                Value::Str(_) => Type::Str,
                Value::Vector(_) => Type::Vector,
                Value::Solid(_) | Value::Painted(_) | Value::Scene(_) => Type::Solid,
                Value::Section(_) => Type::Section,
                Value::Function { .. } => Type::Any,
                Value::Null => Type::Null,
            },
            NodeKind::Vector(_) => Type::Vector,
            NodeKind::Select { then, else_, .. } => {
                let a = self.type_of(*then);
                let b = else_.map(|id| self.type_of(id)).unwrap_or(Type::Null);
                if a == b {
                    a
                } else {
                    Type::Any
                }
            }
            NodeKind::Assert { .. } => Type::Bool,
            NodeKind::Seq { second, .. } => self.type_of(*second),
            NodeKind::Op { name, pos, kw } => {
                let pos_types: Vec<Type> = pos.iter().map(|id| self.type_of(*id)).collect();
                let kw_types: Vec<Type> = kw.iter().map(|(_, id)| self.type_of(*id)).collect();
                infer_op_type(name, &pos_types, &kw_types)
            }
            NodeKind::Param(_)
            | NodeKind::FunctionRef(_)
            | NodeKind::Closure { .. }
            | NodeKind::Call { .. }
            | NodeKind::Apply { .. } => Type::Any,
        }
    }

    fn add_const(&mut self, value: Value, loc: &Loc) -> NodeId {
        let is_number = matches!(value, Value::Number(_));
        let id = self.add_node(NodeKind::Const(value), loc);
        if is_number {
            self.nodes[id.index()].unit = Some(NumberUnit::Unspecified);
        }
        id
    }

    fn add_number(&mut self, value: f64, unit: NumberUnit, loc: &Loc) -> NodeId {
        let id = self.add_const(Value::Number(value), loc);
        self.nodes[id.index()].unit = Some(unit);
        id
    }

    fn add_op(&mut self, name: &str, args: CompiledArgs, loc: &Loc) -> NodeId {
        let mut arg_literals = args.pos_literals;
        arg_literals.extend(args.kw_literals);
        let id = self.add_node(
            NodeKind::Op {
                name: name.to_string(),
                pos: args.pos,
                kw: args.kw,
            },
            loc,
        );
        self.nodes[id.index()].arg_literals = arg_literals;
        id
    }

    fn wrap_asserts(&mut self, mut value: NodeId, asserts: &[NodeId]) -> NodeId {
        for assert in asserts.iter().rev() {
            let loc = self.nodes[assert.index()].loc.clone();
            value = self.add_node(
                NodeKind::Seq {
                    first: *assert,
                    second: value,
                },
                &loc,
            );
        }
        value
    }

    fn compile_block(
        &mut self,
        forms: &[AstNode],
        scope: &ScopeRef,
        skip_params: bool,
    ) -> Result<BlockResult, LingError> {
        let mut last = None;
        let mut asserts = Vec::new();
        if matches!(scope.borrow().kind, ScopeKind::Root | ScopeKind::Part) {
            for form in forms {
                if head_symbol(form) == Some("defun") {
                    self.predeclare_function(form, scope)?;
                }
            }
        }
        for form in forms {
            match head_symbol(form) {
                Some("param") => {
                    if skip_params {
                        continue;
                    }
                    self.compile_param(form, scope)?;
                }
                Some("define") => {
                    self.compile_define(form, scope)?;
                }
                Some("component") => {
                    self.compile_component(form, scope)?;
                }
                Some("use") => {
                    asserts.extend(self.compile_use(form, scope)?);
                }
                Some("datatype") => {
                    self.compile_datatype(form, scope)?;
                }
                Some("defun") => {
                    self.compile_defun(form, scope)?;
                }
                Some("color") => {
                    self.compile_color(form, scope)?;
                }
                Some("assert") => {
                    let node = self.compile_assert(form, scope)?;
                    asserts.push(node);
                }
                _ => {
                    let value = self.compile_expr(form, scope)?;
                    last = Some(value);
                }
            }
        }
        Ok(BlockResult {
            value: last,
            asserts,
        })
    }

    fn compile_expr(&mut self, node: &AstNode, scope: &ScopeRef) -> Result<NodeId, LingError> {
        match &node.kind {
            AstKind::Number(n, unit) => Ok(self.add_number(*n, *unit, &node.loc)),
            AstKind::Str(s) => Ok(self.add_const(Value::Str(s.clone()), &node.loc)),
            AstKind::Bool(b) => Ok(self.add_const(Value::Bool(*b), &node.loc)),
            AstKind::Vector(items) => {
                let mut ids = Vec::with_capacity(items.len());
                for item in items {
                    ids.push(self.compile_expr(item, scope)?);
                }
                Ok(self.add_node(NodeKind::Vector(ids), &node.loc))
            }
            AstKind::Keyword(name) => Err(LingError::new(
                "UNEXPECTED_KEYWORD",
                format!("关键字 :{name} 只能作为操作的命名参数使用。"),
            )
            .with_hint("例如：(box [10 20 30] :center true)。")
            .with_loc(node.loc.clone())),
            AstKind::Symbol(name) => self.compile_symbol(name, &node.loc, scope),
            AstKind::List(_) => self.compile_call(node, scope),
        }
    }

    fn compile_symbol(
        &mut self,
        name: &str,
        loc: &Loc,
        scope: &ScopeRef,
    ) -> Result<NodeId, LingError> {
        if let Some(function) = self.function_names.get(name).copied() {
            return Ok(self.add_node(NodeKind::FunctionRef(function), loc));
        }
        if let Some(binding) = scope_lookup(scope, name) {
            return match binding {
                Binding::Value(id) => Ok(id),
                Binding::Component(component) => Err(LingError::new(
                    "COMPONENT_AS_VALUE",
                    format!("组件 '{}' 不能当作值使用。", component.name),
                )
                .with_hint("组件只能作为调用表达式的开头使用，例如 (enclosure :w 100)。")
                .with_loc(loc.clone())),
            };
        }
        if self.constructors.contains_key(name) {
            return Err(LingError::new(
                "CONSTRUCTOR_AS_VALUE",
                format!("ADT 构造器 '{name}' 不能当作值使用。"),
            )
            .with_hint("构造器只能用于调用，例如 (Some 1)，或用于 match 模式。")
            .with_loc(loc.clone()));
        }
        match name {
            "pi" => return Ok(self.add_number(std::f64::consts::PI, NumberUnit::Scalar, loc)),
            "tau" => return Ok(self.add_number(std::f64::consts::TAU, NumberUnit::Scalar, loc)),
            "e" => return Ok(self.add_number(std::f64::consts::E, NumberUnit::Scalar, loc)),
            _ => {}
        }
        if let Some(def) = builtins::resolve(name) {
            return Err(LingError::new(
                "BUILTIN_AS_VALUE",
                format!("内置操作 '{name}' 不能当作值使用。"),
            )
            .with_hint(format!("请在调用中使用它，例如 ({} ...)。", def.name))
            .with_loc(loc.clone()));
        }
        let mut candidates = scope_names(scope);
        candidates.extend(builtins::names());
        candidates.extend(["pi".to_string(), "tau".to_string(), "e".to_string()]);
        let suggestion = suggest(name, candidates.iter().map(|s| s.as_str()));
        let hint = match suggestion {
            Some(s) => format!(
                "你是不是想用 '{s}'？如果这是参数，请先用 (param {name} ...) 或 (define {name} ...) 定义。"
            ),
            None => "检查拼写；可用参数/定义需先声明。".to_string(),
        };
        Err(
            LingError::new("UNKNOWN_SYMBOL", format!("未知名称 '{name}'。"))
                .with_hint(hint)
                .with_loc(loc.clone()),
        )
    }

    fn split_args(&mut self, node: &AstNode, scope: &ScopeRef) -> Result<CompiledArgs, LingError> {
        let items = node.list().unwrap_or(&[]);
        let mut pos_nodes: Vec<(&AstNode, bool)> = Vec::new();
        let mut kw_nodes: Vec<(String, &AstNode, bool)> = Vec::new();
        let mut seen = HashSet::new();
        let mut i = 1;
        while i < items.len() {
            let item = &items[i];
            match &item.kind {
                AstKind::Keyword(name) => {
                    if !seen.insert(name.clone()) {
                        return Err(LingError::new(
                            "DUPLICATE_KEYWORD",
                            format!("关键字 :{name} 重复出现。"),
                        )
                        .with_hint("每个关键字只写一次。")
                        .with_loc(item.loc.clone()));
                    }
                    let Some(value_node) = items.get(i + 1) else {
                        return Err(LingError::new(
                            "MISSING_KEYWORD_VALUE",
                            format!("关键字 :{name} 缺少值。"),
                        )
                        .with_hint(format!("写法：:{name} 值。"))
                        .with_loc(item.loc.clone()));
                    };
                    if matches!(value_node.kind, AstKind::Keyword(_)) {
                        return Err(LingError::new(
                            "MISSING_KEYWORD_VALUE",
                            format!("关键字 :{name} 缺少值。"),
                        )
                        .with_hint(format!("写法：:{name} 值。"))
                        .with_loc(item.loc.clone()));
                    }
                    kw_nodes.push((
                        name.clone(),
                        value_node,
                        matches!(value_node.kind, AstKind::Number(_, _)),
                    ));
                    i += 2;
                }
                _ => {
                    pos_nodes.push((item, matches!(item.kind, AstKind::Number(_, _))));
                    i += 1;
                }
            }
        }
        let mut pos = Vec::with_capacity(pos_nodes.len());
        let mut pos_literals = Vec::with_capacity(pos_nodes.len());
        for (n, literal) in pos_nodes {
            pos.push(self.compile_expr(n, scope)?);
            pos_literals.push(literal);
        }
        let mut kw = Vec::with_capacity(kw_nodes.len());
        let mut kw_literals = Vec::with_capacity(kw_nodes.len());
        for (name, n, literal) in kw_nodes {
            kw.push((name, self.compile_expr(n, scope)?));
            kw_literals.push(literal);
        }
        Ok(CompiledArgs {
            pos,
            kw,
            pos_literals,
            kw_literals,
        })
    }

    fn compile_call(&mut self, node: &AstNode, scope: &ScopeRef) -> Result<NodeId, LingError> {
        let items = node.list().unwrap_or(&[]);
        if items.is_empty() {
            return Err(LingError::new("EMPTY_FORM", "空列表 () 不是有效表达式。")
                .with_hint("删掉它，或写成 (操作 ...)。")
                .with_loc(node.loc.clone()));
        }
        let Some(head) = items[0].symbol() else {
            return Err(LingError::new(
                "INVALID_HEAD",
                "调用表达式的第一个元素必须是操作名（符号）。",
            )
            .with_hint("例如：(box [10 20 30])；不支持把表达式作为函数名。")
            .with_loc(items[0].loc.clone()));
        };
        match head {
            "if" => return self.compile_if(node, scope),
            "match" => return self.compile_match(node, scope),
            "apply" => return self.compile_apply(node, scope),
            "lambda" => return self.compile_lambda(node, scope),
            "part" => return self.compile_part(node, scope),
            "param" | "define" | "component" | "use" | "color" | "assert" | "datatype"
            | "defun" => {
                return Err(LingError::new(
                    "MISPLACED_STATEMENT",
                    format!("'{head}' 只能作为顶层/组件体中的语句使用，不能嵌在表达式里。"),
                )
                .with_hint("请把这条语句移到所在块（part/component）的顶层。")
                .with_loc(node.loc.clone()))
            }
            _ => {}
        }
        if let Some(function) = self.function_names.get(head).copied() {
            let arity = self.functions[function].params.len();
            if items.len() - 1 != arity {
                return Err(LingError::new(
                    "FUNCTION_ARITY",
                    format!(
                        "函数 '{head}' 需要 {arity} 个参数，但收到 {} 个。",
                        items.len() - 1
                    ),
                )
                .with_hint("函数参数按位置传递，不支持关键字参数。")
                .with_loc(node.loc.clone()));
            }
            let mut args = Vec::with_capacity(items.len() - 1);
            for item in &items[1..] {
                if matches!(item.kind, AstKind::Keyword(_)) {
                    return Err(LingError::new("FUNCTION_ARITY", "函数调用只接受位置参数。")
                        .with_hint("例如：(fact 5) 或 (apply f 5)。")
                        .with_loc(item.loc.clone()));
                }
                args.push(self.compile_expr(item, scope)?);
            }
            return Ok(self.add_node(NodeKind::Call { function, args }, &node.loc));
        }
        if let Some(arity) = self.constructors.get(head).copied() {
            if items.len() - 1 != arity {
                return Err(LingError::new(
                    "CONSTRUCTOR_ARITY",
                    format!(
                        "构造器 '{head}' 需要 {arity} 个字段，但收到 {} 个。",
                        items.len() - 1
                    ),
                )
                .with_hint("检查 datatype 声明和调用参数。")
                .with_loc(node.loc.clone()));
            }
            let mut pos = Vec::with_capacity(items.len());
            pos.push(self.add_const(Value::Str(head.to_string()), &items[0].loc));
            for item in &items[1..] {
                pos.push(self.compile_expr(item, scope)?);
            }
            return Ok(self.add_node(
                NodeKind::Op {
                    name: "variant".to_string(),
                    pos,
                    kw: Vec::new(),
                },
                &node.loc,
            ));
        }
        if let Some(binding) = scope_lookup(scope, head) {
            return match binding {
                Binding::Component(component) => {
                    self.compile_component_call(&component, node, scope)
                }
                Binding::Value(callee) => {
                    let mut args = Vec::with_capacity(items.len() - 1);
                    for item in &items[1..] {
                        if matches!(item.kind, AstKind::Keyword(_)) {
                            return Err(LingError::new(
                                "FUNCTION_ARITY",
                                "函数值调用只接受位置参数。",
                            )
                            .with_hint("例如：(f 5) 或 (apply f 5)。")
                            .with_loc(item.loc.clone()));
                        }
                        args.push(self.compile_expr(item, scope)?);
                    }
                    Ok(self.add_node(NodeKind::Apply { callee, args }, &node.loc))
                }
            };
        }
        if let Some(def) = builtins::resolve(head) {
            let args = self.split_args(node, scope)?;
            self.check_builtin_args(def.name, &args, &node.loc)?;
            return Ok(self.add_op(def.name, args, &node.loc));
        }
        let mut candidates = scope_names(scope);
        candidates.extend(builtins::names());
        candidates.extend(["pi".to_string(), "tau".to_string(), "e".to_string()]);
        let suggestion = suggest(head, candidates.iter().map(|s| s.as_str()));
        let hint = match suggestion {
            Some(s) => format!("你是不是想用 '{s}'？"),
            None => "检查操作名；可通过 ling_capabilities / GET /api/capabilities 获取完整操作表。"
                .to_string(),
        };
        Err(
            LingError::new("UNKNOWN_OPERATION", format!("未知操作 '{head}'。"))
                .with_hint(hint)
                .with_loc(items[0].loc.clone()),
        )
    }

    fn compile_if(&mut self, node: &AstNode, scope: &ScopeRef) -> Result<NodeId, LingError> {
        let items = node.list().unwrap_or(&[]);
        if items.len() < 3 || items.len() > 4 {
            return Err(LingError::new(
                "IF_SYNTAX",
                "if 的写法是 (if 条件 真分支) 或 (if 条件 真分支 假分支)。",
            )
            .with_loc(node.loc.clone()));
        }
        let cond = self.compile_expr(&items[1], scope)?;
        let then = self.compile_expr(&items[2], scope)?;
        let else_ = if let Some(branch) = items.get(3) {
            Some(self.compile_expr(branch, scope)?)
        } else {
            None
        };
        Ok(self.add_node(NodeKind::Select { cond, then, else_ }, &node.loc))
    }

    fn compile_apply(&mut self, node: &AstNode, scope: &ScopeRef) -> Result<NodeId, LingError> {
        let items = node.list().unwrap_or(&[]);
        if items.len() < 2 {
            return Err(
                LingError::new("APPLY_SYNTAX", "apply 的写法是 (apply 函数值 参数...)。")
                    .with_loc(node.loc.clone()),
            );
        }
        let callee = self.compile_expr(&items[1], scope)?;
        let mut args = Vec::with_capacity(items.len() - 2);
        for item in &items[2..] {
            if matches!(item.kind, AstKind::Keyword(_)) {
                return Err(LingError::new("FUNCTION_ARITY", "apply 只接受位置参数。")
                    .with_hint("例如：(apply f 5) 或 (apply f 1 2)。")
                    .with_loc(item.loc.clone()));
            }
            args.push(self.compile_expr(item, scope)?);
        }
        Ok(self.add_node(NodeKind::Apply { callee, args }, &node.loc))
    }

    fn collect_frame_bindings(&self, scope: &ScopeRef) -> Vec<(String, NodeId)> {
        let frame_id = scope.borrow().frame_id;
        let mut seen = HashSet::new();
        let mut entries = Vec::new();
        let mut cursor = Some(scope.clone());
        while let Some(current) = cursor {
            let borrowed = current.borrow();
            if borrowed.frame_id != frame_id {
                break;
            }
            for (name, binding) in &borrowed.vars {
                if let Binding::Value(node) = binding {
                    if seen.insert(name.clone()) {
                        entries.push((name.clone(), *node));
                    }
                }
            }
            cursor = borrowed.parent.clone();
        }
        entries.sort_by(|a, b| a.0.cmp(&b.0));
        entries
    }

    fn used_capture_slots(
        &self,
        root: NodeId,
        arity: usize,
        capture_count: usize,
    ) -> HashSet<usize> {
        let mut used = HashSet::new();
        let mut visited = HashSet::new();
        let mut stack = vec![root];
        while let Some(id) = stack.pop() {
            if !visited.insert(id) {
                continue;
            }
            let node = &self.nodes[id.index()];
            match &node.kind {
                NodeKind::Vector(items) => stack.extend(items.iter().copied()),
                NodeKind::Op { pos, kw, .. } => {
                    stack.extend(pos.iter().copied());
                    stack.extend(kw.iter().map(|(_, id)| *id));
                }
                NodeKind::Select { cond, then, else_ } => {
                    stack.push(*cond);
                    stack.push(*then);
                    if let Some(otherwise) = else_ {
                        stack.push(*otherwise);
                    }
                }
                NodeKind::Assert { cond, message } => {
                    stack.push(*cond);
                    if let Some(message) = message {
                        stack.push(*message);
                    }
                }
                NodeKind::Seq { first, second } => {
                    stack.push(*first);
                    stack.push(*second);
                }
                NodeKind::Param(index) if *index >= arity && *index < arity + capture_count => {
                    used.insert(*index - arity);
                }
                NodeKind::Closure { captures, .. } => {
                    for capture in captures {
                        if let Some(source) = capture {
                            stack.push(*source);
                        }
                    }
                }
                NodeKind::Call { args, .. } => stack.extend(args.iter().copied()),
                NodeKind::Apply { callee, args } => {
                    stack.push(*callee);
                    stack.extend(args.iter().copied());
                }
                NodeKind::Const(_) | NodeKind::FunctionRef(_) | NodeKind::Param(_) => {}
            }
        }
        used
    }

    fn compile_lambda(&mut self, node: &AstNode, scope: &ScopeRef) -> Result<NodeId, LingError> {
        let items = node.list().unwrap_or(&[]);
        if items.len() < 3 {
            return Err(LingError::new(
                "LAMBDA_SYNTAX",
                "lambda 的写法是 (lambda (参数...) 函数体...)，至少需要一个函数体表达式。",
            )
            .with_loc(node.loc.clone()));
        }
        let Some(param_nodes) = items[1].list() else {
            return Err(
                LingError::new("LAMBDA_SYNTAX", "lambda 的参数表必须是 (参数...) 列表。")
                    .with_loc(items[1].loc.clone()),
            );
        };
        let mut params = Vec::with_capacity(param_nodes.len());
        let mut seen = HashSet::new();
        for param in param_nodes {
            let Some(param_name) = param.symbol() else {
                return Err(
                    LingError::new("LAMBDA_SYNTAX", "lambda 的参数名必须是符号。")
                        .with_loc(param.loc.clone()),
                );
            };
            if !seen.insert(param_name.to_string()) {
                return Err(LingError::new(
                    "DUPLICATE_PARAM",
                    format!("lambda 重复定义了参数 '{param_name}'。"),
                )
                .with_loc(param.loc.clone()));
            }
            self.reject_constructor_name(param_name, "lambda 参数", &param.loc)?;
            self.reject_function_name(param_name, "lambda 参数", &param.loc)?;
            params.push(param_name.to_string());
        }
        let function_id = self.functions.len();
        self.functions.push(FunctionDef {
            name: format!("lambda#{function_id}"),
            params: params.clone(),
            capture_count: 0,
            body: NodeId(0),
        });
        let frame_id = self.next_frame_id + 1;
        self.next_frame_id = frame_id;
        let child = new_scope_with_frame(Some(scope.clone()), ScopeKind::Function, frame_id);
        let param_names: HashSet<&str> = params.iter().map(|name| name.as_str()).collect();
        let mut capture_nodes = Vec::new();
        let outer_frame = scope.borrow().frame_id;
        if outer_frame > 0 {
            for (name, source) in self.collect_frame_bindings(scope) {
                if param_names.contains(name.as_str()) {
                    continue;
                }
                let slot = params.len() + capture_nodes.len();
                let loc = self.nodes[source.index()].loc.clone();
                let capture_node = self.add_node(NodeKind::Param(slot), &loc);
                scope_define(&child, name, Binding::Value(capture_node));
                capture_nodes.push(source);
            }
        }
        let capture_count = capture_nodes.len();
        self.functions[function_id].capture_count = capture_count;
        for (index, param_name) in params.iter().enumerate() {
            let node = self.add_node(NodeKind::Param(index), &param_nodes[index].loc);
            scope_define(&child, param_name.clone(), Binding::Value(node));
        }
        let block = self.compile_block(&items[2..], &child, true)?;
        let Some(value) = block.value else {
            return Err(LingError::new("LAMBDA_SYNTAX", "lambda 没有返回表达式。")
                .with_loc(node.loc.clone()));
        };
        let value = self.wrap_asserts(value, &block.asserts);
        self.functions[function_id].body = value;
        let used = self.used_capture_slots(value, params.len(), capture_count);
        let captures: Vec<Option<NodeId>> = capture_nodes
            .into_iter()
            .enumerate()
            .map(|(index, source)| used.contains(&index).then_some(source))
            .collect();
        if capture_count == 0 {
            Ok(self.add_node(NodeKind::FunctionRef(function_id), &node.loc))
        } else {
            Ok(self.add_node(
                NodeKind::Closure {
                    function: function_id,
                    captures,
                },
                &node.loc,
            ))
        }
    }

    fn reject_constructor_name(&self, name: &str, what: &str, loc: &Loc) -> Result<(), LingError> {
        if self.constructors.contains_key(name) {
            return Err(LingError::new(
                "CONSTRUCTOR_NAME",
                format!("'{name}' 已经是 ADT 构造器，不能再用作{what}名。"),
            )
            .with_hint("构造器只用于 (构造器 ...) 调用或 match 模式；请换一个名字。")
            .with_loc(loc.clone()));
        }
        Ok(())
    }

    fn reject_function_name(&self, name: &str, what: &str, loc: &Loc) -> Result<(), LingError> {
        if self.function_names.contains_key(name) {
            return Err(LingError::new(
                "FUNCTION_NAME",
                format!("'{name}' 已经是函数名，不能再用作{what}名。"),
            )
            .with_hint("函数名只在顶层或 part 中定义；请换一个名字。")
            .with_loc(loc.clone()));
        }
        Ok(())
    }

    fn predeclare_function(&mut self, node: &AstNode, scope: &ScopeRef) -> Result<(), LingError> {
        let items = node.list().unwrap_or(&[]);
        if items.len() < 4 {
            return Err(LingError::new(
                "DEFUN_SYNTAX",
                "defun 的写法是 (defun 名称 (参数...) 函数体...)，至少需要一个函数体表达式。",
            )
            .with_loc(node.loc.clone()));
        }
        let Some(name) = items[1].symbol() else {
            return Err(LingError::new("DEFUN_SYNTAX", "defun 的函数名必须是符号。")
                .with_loc(items[1].loc.clone()));
        };
        let scope_kind = scope.borrow().kind;
        if matches!(scope_kind, ScopeKind::Component | ScopeKind::Function) {
            return Err(LingError::new(
                "DEFUN_SCOPE",
                "defun 只能在顶层或 part 中定义，不能在 component/函数内定义。",
            )
            .with_hint("把函数定义移到文件顶层或 part 的语句区。")
            .with_loc(node.loc.clone()));
        }
        let reserved = matches!(
            name,
            "if" | "match"
                | "apply"
                | "lambda"
                | "part"
                | "param"
                | "define"
                | "component"
                | "use"
                | "color"
                | "assert"
                | "datatype"
                | "defun"
        );
        if reserved
            || builtins::resolve(name).is_some()
            || self.constructors.contains_key(name)
            || scope_lookup(scope, name).is_some()
            || self.function_names.contains_key(name)
        {
            return Err(LingError::new(
                "FUNCTION_NAME",
                format!("函数名 '{name}' 与已有操作、构造器或绑定冲突。"),
            )
            .with_hint("换一个函数名，或先删除同名的 param/define/component。")
            .with_loc(items[1].loc.clone()));
        }
        let Some(param_nodes) = items[2].list() else {
            return Err(
                LingError::new("DEFUN_SYNTAX", "defun 的参数表必须是 (参数...) 列表。")
                    .with_loc(items[2].loc.clone()),
            );
        };
        let mut params = Vec::with_capacity(param_nodes.len());
        let mut seen = HashSet::new();
        for param in param_nodes {
            let Some(param_name) = param.symbol() else {
                return Err(LingError::new("DEFUN_SYNTAX", "defun 的参数名必须是符号。")
                    .with_loc(param.loc.clone()));
            };
            if !seen.insert(param_name.to_string()) {
                return Err(LingError::new(
                    "DUPLICATE_PARAM",
                    format!("函数 {name} 重复定义了参数 '{param_name}'。"),
                )
                .with_loc(param.loc.clone()));
            }
            self.reject_constructor_name(param_name, "函数参数", &param.loc)?;
            if param_name == name {
                return Err(
                    LingError::new("FUNCTION_NAME", "函数参数名不能与函数名相同。")
                        .with_hint("递归时直接用函数名，参数换一个名字。")
                        .with_loc(param.loc.clone()),
                );
            }
            self.reject_function_name(param_name, "函数参数", &param.loc)?;
            params.push(param_name.to_string());
        }
        let function_id = self.functions.len();
        self.functions.push(FunctionDef {
            name: name.to_string(),
            params,
            capture_count: 0,
            body: NodeId(0),
        });
        self.function_names.insert(name.to_string(), function_id);
        Ok(())
    }

    fn compile_defun(&mut self, node: &AstNode, scope: &ScopeRef) -> Result<(), LingError> {
        let items = node.list().unwrap_or(&[]);
        if items.len() < 4 {
            return Err(LingError::new(
                "DEFUN_SYNTAX",
                "defun 的写法是 (defun 名称 (参数...) 函数体...)，至少需要一个函数体表达式。",
            )
            .with_loc(node.loc.clone()));
        }
        let Some(name) = items[1].symbol() else {
            return Err(LingError::new("DEFUN_SYNTAX", "defun 的函数名必须是符号。")
                .with_loc(items[1].loc.clone()));
        };
        let scope_kind = scope.borrow().kind;
        if matches!(scope_kind, ScopeKind::Component | ScopeKind::Function) {
            return Err(LingError::new(
                "DEFUN_SCOPE",
                "defun 只能在顶层或 part 中定义，不能在 component/函数内定义。",
            )
            .with_hint("把函数定义移到文件顶层或 part 的语句区。")
            .with_loc(node.loc.clone()));
        }
        let reserved = matches!(
            name,
            "if" | "match"
                | "apply"
                | "lambda"
                | "part"
                | "param"
                | "define"
                | "component"
                | "use"
                | "color"
                | "assert"
                | "datatype"
                | "defun"
        );
        if reserved
            || builtins::resolve(name).is_some()
            || self.constructors.contains_key(name)
            || scope_lookup(scope, name).is_some()
        {
            return Err(LingError::new(
                "FUNCTION_NAME",
                format!("函数名 '{name}' 与已有操作、构造器或绑定冲突。"),
            )
            .with_hint("换一个函数名，或先删除同名的 param/define/component。")
            .with_loc(items[1].loc.clone()));
        }
        let Some(param_nodes) = items[2].list() else {
            return Err(
                LingError::new("DEFUN_SYNTAX", "defun 的参数表必须是 (参数...) 列表。")
                    .with_loc(items[2].loc.clone()),
            );
        };
        let mut params = Vec::with_capacity(param_nodes.len());
        let mut seen = HashSet::new();
        for param in param_nodes {
            let Some(param_name) = param.symbol() else {
                return Err(LingError::new("DEFUN_SYNTAX", "defun 的参数名必须是符号。")
                    .with_loc(param.loc.clone()));
            };
            if !seen.insert(param_name.to_string()) {
                return Err(LingError::new(
                    "DUPLICATE_PARAM",
                    format!("函数 {name} 重复定义了参数 '{param_name}'。"),
                )
                .with_loc(param.loc.clone()));
            }
            self.reject_constructor_name(param_name, "函数参数", &param.loc)?;
            if param_name == name {
                return Err(
                    LingError::new("FUNCTION_NAME", "函数参数名不能与函数名相同。")
                        .with_hint("递归时直接用函数名，参数换一个名字。")
                        .with_loc(param.loc.clone()),
                );
            }
            self.reject_function_name(param_name, "函数参数", &param.loc)?;
            params.push(param_name.to_string());
        }
        let function_id = if let Some(id) = self.function_names.get(name).copied() {
            if self.compiled_functions.contains(&id) {
                return Err(
                    LingError::new("FUNCTION_NAME", format!("函数 '{name}' 被重复定义。"))
                        .with_hint("每个函数名只能定义一个函数体。")
                        .with_loc(items[1].loc.clone()),
                );
            }
            if self.functions[id].params != params {
                return Err(LingError::new(
                    "FUNCTION_NAME",
                    format!("函数 '{name}' 的参数数量在声明和定义之间不一致。"),
                )
                .with_loc(items[1].loc.clone()));
            }
            id
        } else {
            let id = self.functions.len();
            self.functions.push(FunctionDef {
                name: name.to_string(),
                params: params.clone(),
                capture_count: 0,
                body: NodeId(0),
            });
            self.function_names.insert(name.to_string(), id);
            id
        };
        let frame_id = self.next_frame_id + 1;
        self.next_frame_id = frame_id;
        let child = new_scope_with_frame(Some(scope.clone()), ScopeKind::Function, frame_id);
        for (index, param_name) in params.iter().enumerate() {
            let node = self.add_node(NodeKind::Param(index), &param_nodes[index].loc);
            scope_define(&child, param_name.clone(), Binding::Value(node));
        }
        let block = self.compile_block(&items[3..], &child, true)?;
        let Some(value) = block.value else {
            return Err(
                LingError::new("DEFUN_SYNTAX", format!("函数 {name} 没有返回表达式。"))
                    .with_loc(node.loc.clone()),
            );
        };
        let value = self.wrap_asserts(value, &block.asserts);
        self.functions[function_id].body = value;
        self.compiled_functions.insert(function_id);
        Ok(())
    }

    fn compile_datatype(&mut self, node: &AstNode, scope: &ScopeRef) -> Result<(), LingError> {
        let items = node.list().unwrap_or(&[]);
        if items.len() < 3 {
            return Err(LingError::new(
                "DATATYPE_SYNTAX",
                "datatype 的写法是 (datatype 类型名 (构造器 字段...) ...)，至少需要一个构造器。",
            )
            .with_loc(node.loc.clone()));
        }
        let Some(type_name) = items[1].symbol() else {
            return Err(
                LingError::new("DATATYPE_SYNTAX", "datatype 的类型名必须是符号。")
                    .with_loc(items[1].loc.clone()),
            );
        };
        for constructor in &items[2..] {
            let Some(parts) = constructor.list() else {
                return Err(LingError::new(
                    "DATATYPE_SYNTAX",
                    "datatype 的构造器必须写成 (构造器 字段...)。",
                )
                .with_loc(constructor.loc.clone()));
            };
            let Some(name) = parts.first().and_then(|part| part.symbol()) else {
                return Err(LingError::new("DATATYPE_SYNTAX", "构造器名必须是符号。")
                    .with_loc(constructor.loc.clone()));
            };
            let reserved = matches!(
                name,
                "if" | "match"
                    | "apply"
                    | "lambda"
                    | "part"
                    | "param"
                    | "define"
                    | "component"
                    | "use"
                    | "color"
                    | "assert"
                    | "datatype"
                    | "defun"
            );
            if name == "_"
                || reserved
                || builtins::resolve(name).is_some()
                || self.function_names.contains_key(name)
            {
                return Err(LingError::new(
                    "CONSTRUCTOR_NAME",
                    format!(
                        "'{name}' 是保留名或内置操作，不能用作 datatype {type_name} 的构造器。"
                    ),
                )
                .with_hint("换一个构造器名，例如 Some、None、Circle。")
                .with_loc(constructor.loc.clone()));
            }
            if self.constructors.contains_key(name) || scope_lookup(scope, name).is_some() {
                return Err(LingError::new(
                    "DUPLICATE_CONSTRUCTOR",
                    format!("构造器 '{name}' 已经存在。"),
                )
                .with_hint("同一个作用域内构造器名必须唯一；变量、参数和组件名也不要与构造器重名。")
                .with_loc(constructor.loc.clone()));
            }
            for field in &parts[1..] {
                if field.symbol().is_none() {
                    return Err(
                        LingError::new("DATATYPE_SYNTAX", "构造器字段名必须是符号。")
                            .with_loc(field.loc.clone()),
                    );
                }
            }
            self.constructors
                .insert(name.to_string(), parts.len().saturating_sub(1));
        }
        Ok(())
    }

    fn compile_match(&mut self, node: &AstNode, scope: &ScopeRef) -> Result<NodeId, LingError> {
        let items = node.list().unwrap_or(&[]);
        if items.len() < 3 {
            return Err(LingError::new(
                "MATCH_SYNTAX",
                "match 的写法是 (match 表达式 ((构造器 字段...) 分支) ...)，至少需要一个分支。",
            )
            .with_loc(node.loc.clone()));
        }
        let scrutinee = self.compile_expr(&items[1], scope)?;
        let parent_kind = scope.borrow().kind;
        let mut arms: Vec<(String, NodeId)> = Vec::new();
        let mut wildcard: Option<NodeId> = None;
        let mut seen_wildcard = false;
        for arm in &items[2..] {
            if seen_wildcard {
                return Err(LingError::new(
                    "MATCH_SYNTAX",
                    "通配符分支 (_ 分支) 必须是 match 的最后一个分支。",
                )
                .with_loc(arm.loc.clone()));
            }
            let Some(parts) = arm.list() else {
                return Err(LingError::new(
                    "MATCH_SYNTAX",
                    "match 分支必须写成 ((构造器 字段...) 结果表达式)。",
                )
                .with_loc(arm.loc.clone()));
            };
            if parts.len() != 2 {
                return Err(LingError::new(
                    "MATCH_SYNTAX",
                    "match 分支必须写成 ((构造器 字段...) 结果表达式)。",
                )
                .with_loc(arm.loc.clone()));
            }
            let pattern = &parts[0];
            if pattern.symbol() == Some("_") {
                let child = new_scope(Some(scope.clone()), parent_kind);
                wildcard = Some(self.compile_expr(&parts[1], &child)?);
                seen_wildcard = true;
                continue;
            }
            let Some(pattern_items) = pattern.list() else {
                return Err(LingError::new(
                    "MATCH_SYNTAX",
                    "分支模式必须是 (构造器 字段...) 或通配符 _。",
                )
                .with_loc(pattern.loc.clone()));
            };
            let Some(constructor) = pattern_items.first().and_then(|part| part.symbol()) else {
                return Err(
                    LingError::new("MATCH_SYNTAX", "分支模式的第一个元素必须是构造器名。")
                        .with_loc(pattern.loc.clone()),
                );
            };
            let Some(arity) = self.constructors.get(constructor).copied() else {
                return Err(LingError::new(
                    "UNKNOWN_CONSTRUCTOR",
                    format!("未知构造器 '{constructor}'。"),
                )
                .with_hint("先用 (datatype 类型名 (构造器 字段...)) 声明构造器。")
                .with_loc(pattern.loc.clone()));
            };
            if pattern_items.len() - 1 != arity {
                return Err(LingError::new(
                    "CONSTRUCTOR_ARITY",
                    format!(
                        "构造器 '{constructor}' 需要 {arity} 个字段，但模式中写了 {} 个。",
                        pattern_items.len() - 1
                    ),
                )
                .with_loc(pattern.loc.clone()));
            }
            let mut bindings = Vec::new();
            let mut seen_names = HashSet::new();
            for (index, field) in pattern_items[1..].iter().enumerate() {
                let Some(name) = field.symbol() else {
                    return Err(LingError::new("MATCH_SYNTAX", "模式字段必须是变量名或 _。")
                        .with_loc(field.loc.clone()));
                };
                if name == "_" {
                    continue;
                }
                self.reject_constructor_name(name, "模式变量", &field.loc)?;
                self.reject_function_name(name, "模式变量", &field.loc)?;
                if !seen_names.insert(name.to_string()) {
                    return Err(LingError::new(
                        "MATCH_DUPLICATE",
                        format!("模式字段 '{name}' 重复绑定。"),
                    )
                    .with_loc(field.loc.clone()));
                }
                bindings.push((name.to_string(), index));
            }
            let child = new_scope(Some(scope.clone()), parent_kind);
            for (name, index) in bindings {
                let index_node = self.add_number(index as f64, NumberUnit::Scalar, &pattern.loc);
                let field_node = self.add_node(
                    NodeKind::Op {
                        name: "variant-field".to_string(),
                        pos: vec![scrutinee, index_node],
                        kw: Vec::new(),
                    },
                    &pattern.loc,
                );
                scope_define(&child, name, Binding::Value(field_node));
            }
            let body = self.compile_expr(&parts[1], &child)?;
            arms.push((constructor.to_string(), body));
        }
        if arms.is_empty() && wildcard.is_none() {
            return Err(LingError::new("MATCH_SYNTAX", "match 至少需要一个分支。")
                .with_loc(node.loc.clone()));
        }
        let mut fallback = wildcard.unwrap_or_else(|| self.add_const(Value::Null, &node.loc));
        if !arms.is_empty() {
            let tag_node = self.add_node(
                NodeKind::Op {
                    name: "variant-tag".to_string(),
                    pos: vec![scrutinee],
                    kw: Vec::new(),
                },
                &node.loc,
            );
            for (tag, body) in arms.into_iter().rev() {
                let tag_const = self.add_const(Value::Str(tag), &node.loc);
                let cond = self.add_node(
                    NodeKind::Op {
                        name: "==".to_string(),
                        pos: vec![tag_node, tag_const],
                        kw: Vec::new(),
                    },
                    &node.loc,
                );
                fallback = self.add_node(
                    NodeKind::Select {
                        cond,
                        then: body,
                        else_: Some(fallback),
                    },
                    &node.loc,
                );
            }
        }
        Ok(fallback)
    }

    fn compile_part(&mut self, node: &AstNode, scope: &ScopeRef) -> Result<NodeId, LingError> {
        let items = node.list().unwrap_or(&[]);
        let mut body = &items[1..];
        let mut name: Option<String> = None;
        if let Some(first) = body.first() {
            if let AstKind::Str(s) = &first.kind {
                name = Some(s.clone());
                body = &body[1..];
            }
        }
        if body.is_empty() {
            return Err(LingError::new("PART_EMPTY", "part 里没有几何表达式。")
                .with_hint("part 的最后一部分必须是一个求值为实体的表达式，例如 (part \"box\" (box [10 20 30]))。")
                .with_loc(node.loc.clone()));
        }
        if let Some(name) = name {
            self.state.name = Some(name);
        } else if self.state.name.is_none() {
            self.state.name = Some("model".to_string());
        }
        self.state.params.retain(|p| p.scope != "part");
        let part_scope = new_scope(Some(scope.clone()), ScopeKind::Part);
        let block = self.compile_block(body, &part_scope, false)?;
        let Some(value) = block.value else {
            return Err(LingError::new("NO_GEOMETRY", "part 中没有可用的几何结果。")
                .with_hint("part 最后需要一个几何表达式（box、union、subtract 等）。")
                .with_loc(node.loc.clone()));
        };
        let value = self.wrap_asserts(value, &block.asserts);
        let ty = self.type_of(value);
        if !matches!(ty, Type::Solid | Type::Any) {
            let loc = self.nodes[value.index()].loc.clone();
            return Err(LingError::new(
                "NOT_A_SOLID",
                format!(
                    "part 的结果必须是三维实体，但编译期推断为{}。",
                    ty.describe()
                ),
            )
            .with_hint("part 最后一条几何表达式必须返回实体；二维截面需要先 extrude/revolve。")
            .with_loc(loc));
        }
        Ok(value)
    }

    fn compile_param(&mut self, node: &AstNode, scope: &ScopeRef) -> Result<NodeId, LingError> {
        let spec = parse_param_form(node)?;
        self.reject_constructor_name(&spec.name, "参数", &spec.loc)?;
        self.reject_function_name(&spec.name, "参数", &spec.loc)?;
        let kind = scope.borrow().kind;
        let is_top = matches!(kind, ScopeKind::Root | ScopeKind::Part);
        let value = if is_top && self.overrides.contains_key(&spec.name) {
            let override_value = self.overrides.get(&spec.name).unwrap().clone();
            if !override_value.is_primitive() {
                return Err(LingError::new(
                    "PARAM_INVALID",
                    format!(
                        "参数 '{}' 的覆盖值必须是数字、布尔值、字符串或向量。",
                        spec.name
                    ),
                )
                .with_loc(node.loc.clone()));
            }
            self.state.applied_overrides.insert(spec.name.clone());
            self.add_const(override_value, &node.loc)
        } else {
            self.compile_expr(&spec.default, scope)?
        };
        scope_define(scope, spec.name.clone(), Binding::Value(value));
        if is_top {
            let scope_name = if kind == ScopeKind::Root {
                "root"
            } else {
                "part"
            };
            self.state
                .params
                .retain(|p| !(p.name == spec.name && p.scope == scope_name));
            self.state.params.push(ParamBinding {
                name: spec.name.clone(),
                node: value,
                description: if spec.description.is_empty() {
                    None
                } else {
                    Some(spec.description.clone())
                },
                tolerance: spec.tolerance,
                scope: scope_name,
                component: None,
            });
        }
        Ok(value)
    }

    fn compile_define(&mut self, node: &AstNode, scope: &ScopeRef) -> Result<(), LingError> {
        let items = node.list().unwrap_or(&[]);
        if items.len() != 3 {
            return Err(
                LingError::new("DEFINE_SYNTAX", "define 的写法是 (define 名称 表达式)。")
                    .with_hint("例如：(define base (box [100 80 6]))。")
                    .with_loc(node.loc.clone()),
            );
        }
        let Some(name) = items[1].symbol() else {
            return Err(LingError::new("DEFINE_SYNTAX", "define 的名称必须是符号。")
                .with_loc(items[1].loc.clone()));
        };
        self.reject_constructor_name(name, "变量", &items[1].loc)?;
        self.reject_function_name(name, "变量", &items[1].loc)?;
        let value = self.compile_expr(&items[2], scope)?;
        scope_define(scope, name.to_string(), Binding::Value(value));
        Ok(())
    }

    fn compile_component(&mut self, node: &AstNode, scope: &ScopeRef) -> Result<(), LingError> {
        let items = node.list().unwrap_or(&[]);
        if items.len() < 2 {
            return Err(LingError::new(
                "COMPONENT_SYNTAX",
                "component 需要组件名，例如 (component enclosure ...)。",
            )
            .with_loc(node.loc.clone()));
        }
        let Some(name) = items[1].symbol() else {
            return Err(
                LingError::new("COMPONENT_SYNTAX", "component 的组件名必须是符号。")
                    .with_hint("组件名使用不带引号的符号，例如 enclosure 或 phone-stand。")
                    .with_loc(items[1].loc.clone()),
            );
        };
        self.reject_constructor_name(name, "组件", &items[1].loc)?;
        self.reject_function_name(name, "组件", &items[1].loc)?;
        let body: Vec<AstNode> = items[2..].to_vec();
        let mut params: Vec<CompParam> = Vec::new();
        let mut seen = HashSet::new();
        for form in &body {
            if head_symbol(form) == Some("param") {
                let spec = parse_param_form(form)?;
                if !seen.insert(spec.name.clone()) {
                    return Err(LingError::new(
                        "DUPLICATE_PARAM",
                        format!("组件 {name} 重复定义了参数 '{}'。", spec.name),
                    )
                    .with_hint("删除重复的 param。")
                    .with_loc(spec.loc.clone()));
                }
                params.push(spec);
            }
        }
        let component = Rc::new(ComponentDef {
            name: name.to_string(),
            params,
            body,
            closure: scope.clone(),
            file: self.current_file(),
            loc: node.loc.clone(),
        });
        scope_define(scope, name.to_string(), Binding::Component(component));
        Ok(())
    }

    fn compile_component_call(
        &mut self,
        component: &Rc<ComponentDef>,
        node: &AstNode,
        caller_scope: &ScopeRef,
    ) -> Result<NodeId, LingError> {
        if self
            .component_stack
            .iter()
            .any(|active| Rc::ptr_eq(active, component))
        {
            return Err(LingError::new(
                "RECURSION_UNSUPPORTED",
                format!(
                    "组件 {} 出现递归调用；Ling 2 的功能图不支持递归组件。",
                    component.name
                ),
            )
            .with_hint("把递归改成固定参数或有界的组件调用；递归组件将在后续的运行时层恢复。")
            .with_loc(node.loc.clone()));
        }
        let args = self.split_args(node, caller_scope)?;
        if args.pos.len() > component.params.len() {
            return Err(LingError::new(
                "ARG_COUNT",
                format!(
                    "组件 {} 最多接受 {} 个位置参数，但得到 {} 个。",
                    component.name,
                    component.params.len(),
                    args.pos.len()
                ),
            )
            .with_hint(if component.params.is_empty() {
                "该组件没有参数。".to_string()
            } else {
                format!(
                    "推荐使用关键字参数：{}。",
                    component
                        .params
                        .iter()
                        .map(|p| format!(":{}", p.name))
                        .collect::<Vec<_>>()
                        .join(" ")
                )
            })
            .with_loc(node.loc.clone()));
        }
        let mut explicit: HashMap<String, NodeId> = HashMap::new();
        for (i, value) in args.pos.iter().enumerate() {
            explicit.insert(component.params[i].name.clone(), *value);
        }
        for (key, value) in &args.kw {
            if !component.params.iter().any(|p| &p.name == key) {
                let names: Vec<String> = component.params.iter().map(|p| p.name.clone()).collect();
                let suggestion = suggest(key, names.iter().map(|s| s.as_str()));
                return Err(LingError::new(
                    "UNKNOWN_PARAMETER",
                    format!("组件 {} 没有参数 '{}'。", component.name, key),
                )
                .with_hint(if names.is_empty() {
                    "该组件没有参数。".to_string()
                } else {
                    format!(
                        "可用参数：{}。{}",
                        names.join("、"),
                        suggestion
                            .map(|s| format!("你是不是想用 '{s}'？"))
                            .unwrap_or_default()
                    )
                })
                .with_loc(node.loc.clone()));
            }
            if explicit.contains_key(key) {
                return Err(LingError::new(
                    "DUPLICATE_ARG",
                    format!(
                        "组件 {} 的参数 '{}' 被重复赋值（位置参数和关键字参数各一次）。",
                        component.name, key
                    ),
                )
                .with_hint("每个参数只赋值一次。")
                .with_loc(node.loc.clone()));
            }
            explicit.insert(key.clone(), *value);
        }

        let caller_kind = caller_scope.borrow().kind;
        let caller_frame = caller_scope.borrow().frame_id;
        let child = new_scope_with_frame(
            Some(component.closure.clone()),
            ScopeKind::Component,
            caller_frame,
        );
        let mut bound: Vec<ParamBinding> = Vec::new();
        self.component_stack.push(component.clone());
        if let Some(file) = &component.file {
            self.file_stack.push(file.clone());
        }
        let compile_result = (|| -> Result<NodeId, LingError> {
            for param in &component.params {
                let value = if let Some(value) = explicit.get(&param.name) {
                    *value
                } else if matches!(caller_kind, ScopeKind::Root | ScopeKind::Part)
                    && self.overrides.contains_key(&param.name)
                {
                    let override_value = self.overrides.get(&param.name).unwrap().clone();
                    if !override_value.is_primitive() {
                        return Err(LingError::new(
                            "PARAM_INVALID",
                            format!("参数 '{}' 的覆盖值必须是原始值或向量。", param.name),
                        )
                        .with_loc(param.loc.clone()));
                    }
                    self.state.applied_overrides.insert(param.name.clone());
                    self.add_const(override_value, &param.loc)
                } else {
                    self.compile_expr(&param.default, &child)?
                };
                scope_define(&child, param.name.clone(), Binding::Value(value));
                bound.push(ParamBinding {
                    name: param.name.clone(),
                    node: value,
                    description: if param.description.is_empty() {
                        None
                    } else {
                        Some(param.description.clone())
                    },
                    tolerance: param.tolerance,
                    scope: "component",
                    component: Some(component.name.clone()),
                });
            }
            if caller_kind == ScopeKind::Root {
                self.state.component_calls.push(ComponentCallBinding {
                    name: component.name.clone(),
                    params: bound.clone(),
                });
            }
            let block = self.compile_block(&component.body, &child, true)?;
            let value = block
                .value
                .unwrap_or_else(|| self.add_const(Value::Null, &component.loc));
            Ok(self.wrap_asserts(value, &block.asserts))
        })();
        if component.file.is_some() {
            self.file_stack.pop();
        }
        self.component_stack.pop();
        compile_result
    }

    fn compile_use(&mut self, node: &AstNode, scope: &ScopeRef) -> Result<Vec<NodeId>, LingError> {
        let items = node.list().unwrap_or(&[]);
        if items.len() != 2 {
            return Err(LingError::new(
                "USE_SYNTAX",
                "use 的写法是 (use \"路径\")，例如 (use \"std\")。",
            )
            .with_hint("Ling 2 的 use 只接受字符串字面量路径。")
            .with_loc(node.loc.clone()));
        }
        let Some(spec) = items[1].string() else {
            return Err(LingError::new("TYPE_ERROR", "use 需要字符串字面量路径。")
                .with_hint("例如：(use \"std\")。")
                .with_loc(items[1].loc.clone()));
        };
        let from_file = self.current_file();
        let loaded = self
            .loader
            .load(spec, from_file.as_deref())
            .map_err(|e| e.attach_loc(&node.loc))?;
        if self.file_stack.contains(&loaded.file) {
            return Err(LingError::new(
                "USE_CYCLE",
                format!("use 出现循环引用：{}", loaded.file.display()),
            )
            .with_hint("检查被 use 的文件是否又直接或间接 use 了调用者。")
            .with_loc(node.loc.clone()));
        }
        self.file_stack.push(loaded.file.clone());
        let result = self.compile_block(&loaded.forms, scope, false);
        self.file_stack.pop();
        let block = result?;
        Ok(block.asserts)
    }

    fn compile_color(&mut self, node: &AstNode, scope: &ScopeRef) -> Result<(), LingError> {
        let items = node.list().unwrap_or(&[]);
        if items.len() != 2 {
            return Err(LingError::new(
                "COLOR_SYNTAX",
                "color 的写法是 (color \"#RRGGBB\") 或 (color #RRGGBB)。",
            )
            .with_hint(format!(
                "也可以使用常用颜色名：{} 等。",
                crate::color::color_names()
                    .into_iter()
                    .take(12)
                    .collect::<Vec<_>>()
                    .join("、")
            ))
            .with_loc(node.loc.clone()));
        }
        let value = self.compile_expr(&items[1], scope)?;
        self.state.color = Some(value);
        Ok(())
    }

    fn compile_assert(&mut self, node: &AstNode, scope: &ScopeRef) -> Result<NodeId, LingError> {
        let items = node.list().unwrap_or(&[]);
        if items.len() < 2 || items.len() > 3 {
            return Err(LingError::new(
                "ASSERT_SYNTAX",
                "assert 的写法是 (assert 条件) 或 (assert 条件 \"失败说明\")。",
            )
            .with_loc(node.loc.clone()));
        }
        let cond = self.compile_expr(&items[1], scope)?;
        let message = if let Some(message_node) = items.get(2) {
            Some(self.compile_expr(message_node, scope)?)
        } else {
            None
        };
        Ok(self.add_node(NodeKind::Assert { cond, message }, &node.loc))
    }
}

fn first_geometry_type(types: &[Type]) -> Type {
    types
        .iter()
        .copied()
        .find(|ty| matches!(ty, Type::Solid | Type::Section))
        .unwrap_or(Type::Any)
}

fn homogeneous_geometry_type(types: &[Type]) -> Type {
    let mut found: Option<Type> = None;
    for ty in types {
        match ty {
            Type::Solid | Type::Section => {
                if let Some(existing) = found {
                    if existing != *ty {
                        return Type::Any;
                    }
                } else {
                    found = Some(*ty);
                }
            }
            Type::Any => {}
            _ => return Type::Any,
        }
    }
    found.unwrap_or(Type::Any)
}

fn infer_op_type(name: &str, pos: &[Type], _kw: &[Type]) -> Type {
    match name {
        "box" | "cube" | "cylinder" | "cone" | "sphere" | "torus" | "extrude" | "revolve"
        | "loft" | "sweep" | "hole" | "thread" | "thread-rod" | "mate" | "paint" | "scene" => {
            Type::Solid
        }
        "square" | "circle" | "poly" | "polygon" => Type::Section,
        "import-step" | "step" | "import-obj" | "import-glb" => Type::Solid,
        "union" | "subtract" | "difference" | "cut" | "intersect" | "intersection" | "hull" => {
            homogeneous_geometry_type(pos)
        }
        "move" | "rotate" | "scale" | "mirror" | "fillet" | "chamfer" => first_geometry_type(pos),
        "pattern" | "ring" => pos
            .first()
            .copied()
            .filter(|ty| ty.is_geometry())
            .unwrap_or(Type::Any),
        "shell" => Type::Solid,
        "offset" | "slice" | "project" => Type::Section,
        "edge-ids" | "face-ids" | "cross" => Type::Vector,
        "variant" => Type::Any,
        "variant-tag" => Type::Str,
        "variant-field" => Type::Any,
        "dot" => Type::Number,
        "+" | "-" | "*" | "/" => {
            if pos.iter().any(|ty| *ty == Type::Vector) {
                Type::Vector
            } else {
                Type::Number
            }
        }
        "==" | "!=" | ">" | ">=" | "<" | "<=" => Type::Bool,
        "min" | "max" | "abs" | "sqrt" | "floor" | "ceil" | "round" | "sign" | "sin" | "cos"
        | "tan" | "asin" | "acos" | "atan" | "atan2" | "clamp" | "lerp" | "hypot" | "pow" | "^"
        | "%" => Type::Number,
        _ => Type::Any,
    }
}

fn parse_param_form(node: &AstNode) -> Result<CompParam, LingError> {
    let items = node.list().unwrap_or(&[]);
    let Some(name_node) = items.get(1) else {
        return Err(
            LingError::new("PARAM_SYNTAX", "param 的第一个参数必须是参数名（符号）。")
                .with_hint("写法：(param width 100 \"宽度\")。")
                .with_loc(node.loc.clone()),
        );
    };
    let Some(name) = name_node.symbol() else {
        return Err(
            LingError::new("PARAM_SYNTAX", "param 的第一个参数必须是参数名（符号）。")
                .with_hint("写法：(param width 100 \"宽度\")。")
                .with_loc(name_node.loc.clone()),
        );
    };
    if items.len() < 3 {
        return Err(
            LingError::new("PARAM_SYNTAX", format!("param '{name}' 缺少默认值。"))
                .with_hint("写法：(param width 100 \"宽度\")。")
                .with_loc(node.loc.clone()),
        );
    }
    let mut description = String::new();
    let mut tolerance = None;
    let mut index = 3;
    while index < items.len() {
        match &items[index].kind {
            AstKind::Str(text) => {
                if !description.is_empty() {
                    return Err(LingError::new(
                        "PARAM_SYNTAX",
                        format!("param '{name}' 只能有一个描述字符串。"),
                    )
                    .with_hint("例如：(param width 100 \"宽度\" :tol 0.1)。")
                    .with_loc(items[index].loc.clone()));
                }
                description = text.clone();
                index += 1;
            }
            AstKind::Keyword(key) if key == "tol" || key == "tolerance" => {
                let Some(value_node) = items.get(index + 1) else {
                    return Err(LingError::new(
                        "PARAM_SYNTAX",
                        format!("param '{name}' 的 :tol 缺少数值。"),
                    )
                    .with_hint("例如：(param width 100 \"宽度\" :tol 0.1)。")
                    .with_loc(items[index].loc.clone()));
                };
                match &value_node.kind {
                    AstKind::Number(value, unit) => {
                        if !value.is_finite() || *value < 0.0 {
                            return Err(LingError::new(
                                "VALUE_RANGE",
                                format!("param '{name}' 的 :tol 必须是非负有限数。"),
                            )
                            .with_hint("公差是 ± 值；0 表示精确。")
                            .with_loc(value_node.loc.clone()));
                        }
                        if !matches!(*unit, NumberUnit::Unspecified | NumberUnit::Length) {
                            return Err(LingError::new(
                                "PARAM_SYNTAX",
                                format!("param '{name}' 的 :tol 必须是长度数值。"),
                            )
                            .with_hint("例如 :tol 0.1 或 :tol 0.1mm；角度/无量纲不能作为长度公差。")
                            .with_loc(value_node.loc.clone()));
                        }
                        tolerance = Some(*value);
                    }
                    _ => {
                        return Err(LingError::new(
                            "PARAM_SYNTAX",
                            format!("param '{name}' 的 :tol 必须是数字字面量。"),
                        )
                        .with_hint("例如：(param width 100 :tol 0.1)；当前不支持表达式公差。")
                        .with_loc(value_node.loc.clone()));
                    }
                }
                index += 2;
            }
            _ => {
                return Err(LingError::new(
                    "PARAM_SYNTAX",
                    format!("param '{name}' 的参数无法识别。"),
                )
                .with_hint(
                    "param 接受：名称、默认值、可选描述字符串，以及可选 :tol（± 长度公差）。",
                )
                .with_loc(items[index].loc.clone()));
            }
        }
    }
    Ok(CompParam {
        name: name.to_string(),
        default: items[2].clone(),
        description,
        tolerance,
        loc: node.loc.clone(),
    })
}
