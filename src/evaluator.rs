use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;

use crate::builtins::{self, Args};
use crate::color::{color_names, normalize_color};
use crate::env::{env_define, env_info, env_lookup, env_names, new_env, EnvKind, EnvRef};
use crate::error::{suggest, LingError, Loc};
use crate::loader::Loader;
use crate::parser::{head_symbol, Node, NodeKind};
use crate::value::{Component, ParamRecord, ParamSpec, Value};

const CONSTANTS: &[(&str, f64)] = &[
    ("pi", std::f64::consts::PI),
    ("tau", std::f64::consts::TAU),
    ("e", std::f64::consts::E),
];

#[derive(Clone)]
pub struct Warning {
    pub code: &'static str,
    pub message: String,
}

#[derive(Clone)]
pub struct ComponentCall {
    pub name: String,
    pub params: Vec<ParamRecord>,
}

pub struct RunState {
    pub overrides: HashMap<String, Value>,
    pub applied_overrides: HashSet<String>,
    pub params: Vec<ParamRecord>,
    pub name: Option<String>,
    pub color: Option<String>,
    pub warnings: Vec<Warning>,
    pub component_calls: Vec<ComponentCall>,
}

impl RunState {
    pub fn new(overrides: HashMap<String, Value>) -> Self {
        Self {
            overrides,
            applied_overrides: HashSet::new(),
            params: Vec::new(),
            name: None,
            color: None,
            warnings: Vec::new(),
            component_calls: Vec::new(),
        }
    }
}

pub struct BlockResult {
    pub has_value: bool,
    pub value: Option<Value>,
}

pub struct Evaluator<'a> {
    pub loader: &'a mut Loader,
    pub state: RunState,
    file_stack: Vec<PathBuf>,
    call_stack: Vec<String>,
}

impl<'a> Evaluator<'a> {
    pub fn new(loader: &'a mut Loader, state: RunState) -> Self {
        Self {
            loader,
            state,
            file_stack: Vec::new(),
            call_stack: Vec::new(),
        }
    }

    pub fn run(
        &mut self,
        forms: &[Node],
        env: &EnvRef,
        root_file: &std::path::Path,
    ) -> Result<BlockResult, LingError> {
        self.file_stack.push(root_file.to_path_buf());
        let result = self.eval_block(forms, env, false);
        self.file_stack.pop();
        result
    }

    fn eval_block(
        &mut self,
        forms: &[Node],
        env: &EnvRef,
        skip_params: bool,
    ) -> Result<BlockResult, LingError> {
        let mut last: Option<Value> = None;
        let mut has_value = false;
        for form in forms {
            match head_symbol(form) {
                Some("param") => {
                    if !skip_params {
                        self.eval_param_form(form, env)?;
                    }
                    continue;
                }
                Some("define") => {
                    self.eval_define(form, env)?;
                    continue;
                }
                Some("component") => {
                    self.eval_component(form, env)?;
                    continue;
                }
                Some("use") => {
                    self.eval_use(form, env)?;
                    continue;
                }
                Some("color") => {
                    self.eval_color(form, env)?;
                    continue;
                }
                Some("assert") => {
                    self.eval_assert(form, env)?;
                    continue;
                }
                _ => {}
            }
            let value = self.eval_expr(form, env)?;
            last = Some(value);
            has_value = true;
        }
        Ok(BlockResult {
            has_value,
            value: last,
        })
    }

    fn eval_expr(&mut self, node: &Node, env: &EnvRef) -> Result<Value, LingError> {
        self.eval_expr_inner(node, env)
            .map_err(|err| err.attach_loc(&node.loc))
    }

    fn eval_expr_inner(&mut self, node: &Node, env: &EnvRef) -> Result<Value, LingError> {
        match &node.kind {
            NodeKind::Number(n) => Ok(Value::Number(*n)),
            NodeKind::Str(s) => Ok(Value::Str(s.clone())),
            NodeKind::Bool(b) => Ok(Value::Bool(*b)),
            NodeKind::Vector(items) => {
                let mut out = Vec::with_capacity(items.len());
                for item in items {
                    out.push(self.eval_expr(item, env)?);
                }
                Ok(Value::Vector(out))
            }
            NodeKind::Keyword(name) => Err(LingError::new(
                "UNEXPECTED_KEYWORD",
                format!("关键字 :{name} 只能作为操作的命名参数使用。"),
            )
            .with_hint("例如：(box [10 20 30] :center true)。")),
            NodeKind::Symbol(name) => self.eval_symbol(name, &node.loc, env),
            NodeKind::List(_) => self.eval_list(node, env),
        }
    }

    fn eval_symbol(&mut self, name: &str, loc: &Loc, env: &EnvRef) -> Result<Value, LingError> {
        if let Some(value) = env_lookup(env, name) {
            return Ok(value);
        }
        for (const_name, value) in CONSTANTS {
            if *const_name == name {
                return Ok(Value::Number(*value));
            }
        }
        if let Some(def) = builtins::resolve(name) {
            return Err(LingError::new(
                "BUILTIN_AS_VALUE",
                format!("内置操作 '{name}' 不能当作值使用。"),
            )
            .with_hint(format!("请在调用中使用它，例如 ({} ...)。", def.name))
            .with_loc(loc.clone()));
        }
        let mut candidates = env_names(env);
        candidates.extend(builtins::names());
        candidates.extend(CONSTANTS.iter().map(|(n, _)| n.to_string()));
        let suggestion = suggest(name, candidates.iter().map(|s| s.as_str()));
        let hint = match suggestion {
            Some(s) => format!("你是不是想用 '{s}'？如果这是参数，请先用 (param {name} ...) 或 (define {name} ...) 定义。"),
            None => "检查拼写；可用参数/定义需先声明。完整操作表可通过 ling_capabilities / GET /api/capabilities 获取。".to_string(),
        };
        Err(
            LingError::new("UNKNOWN_SYMBOL", format!("未知名称 '{name}'。"))
                .with_hint(hint)
                .with_loc(loc.clone()),
        )
    }

    fn eval_list(&mut self, node: &Node, env: &EnvRef) -> Result<Value, LingError> {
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
        if head == "if" {
            return self.eval_if(node, env);
        }
        if head == "part" {
            return self.eval_part(node, env);
        }
        if matches!(
            head,
            "param" | "define" | "component" | "use" | "color" | "assert"
        ) {
            return Err(LingError::new(
                "MISPLACED_STATEMENT",
                format!("'{head}' 只能作为顶层/组件体中的语句使用，不能嵌在表达式里。"),
            )
            .with_hint("请把这条语句移到所在块（part/component）的顶层。")
            .with_loc(node.loc.clone()));
        }

        if let Some(value) = env_lookup(env, head) {
            if let Value::Component(component) = &value {
                return self.call_component(&component.clone(), node, env);
            }
            return Err(LingError::new(
                "NOT_CALLABLE",
                format!("'{head}' 不是可调用的操作，它是{}。", value.describe()),
            )
            .with_hint("变量/常量不能像函数一样调用；请直接使用它，或检查是否重名。")
            .with_loc(items[0].loc.clone()));
        }

        if let Some(def) = builtins::resolve(head) {
            let args = self.split_and_eval_args(node, env)?;
            return builtins::call_builtin(def, args).map_err(|e| e.attach_loc(&node.loc));
        }

        let mut candidates = env_names(env);
        candidates.extend(builtins::names());
        candidates.extend(CONSTANTS.iter().map(|(n, _)| n.to_string()));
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

    fn split_and_eval_args(&mut self, node: &Node, env: &EnvRef) -> Result<Args, LingError> {
        let items = node.list().unwrap_or(&[]);
        let mut pos_nodes: Vec<&Node> = Vec::new();
        let mut kw_nodes: HashMap<String, &Node> = HashMap::new();
        let mut i = 1;
        while i < items.len() {
            let item = &items[i];
            match &item.kind {
                NodeKind::Keyword(name) => {
                    if kw_nodes.contains_key(name) {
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
                    if matches!(value_node.kind, NodeKind::Keyword(_)) {
                        return Err(LingError::new(
                            "MISSING_KEYWORD_VALUE",
                            format!("关键字 :{name} 缺少值。"),
                        )
                        .with_hint(format!("写法：:{name} 值。"))
                        .with_loc(item.loc.clone()));
                    }
                    kw_nodes.insert(name.clone(), value_node);
                    i += 2;
                }
                _ => {
                    pos_nodes.push(item);
                    i += 1;
                }
            }
        }
        let mut pos = Vec::with_capacity(pos_nodes.len());
        for n in pos_nodes {
            pos.push(self.eval_expr(n, env)?);
        }
        let mut kw = HashMap::new();
        for (key, n) in kw_nodes {
            kw.insert(key, self.eval_expr(n, env)?);
        }
        Ok(Args { pos, kw })
    }

    fn eval_if(&mut self, node: &Node, env: &EnvRef) -> Result<Value, LingError> {
        let items = node.list().unwrap_or(&[]);
        if items.len() < 3 || items.len() > 4 {
            return Err(LingError::new(
                "IF_SYNTAX",
                "if 的写法是 (if 条件 真分支) 或 (if 条件 真分支 假分支)。",
            )
            .with_loc(node.loc.clone()));
        }
        let cond = self.eval_expr(&items[1], env)?;
        if cond.is_truthy() {
            self.eval_expr(&items[2], env)
        } else if items.len() == 4 {
            self.eval_expr(&items[3], env)
        } else {
            Ok(Value::Null)
        }
    }

    fn eval_part(&mut self, node: &Node, env: &EnvRef) -> Result<Value, LingError> {
        let items = node.list().unwrap_or(&[]);
        let mut body = &items[1..];
        let mut name: Option<String> = None;
        if let Some(first) = body.first() {
            if let NodeKind::Str(s) = &first.kind {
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
        let file = env_info(env).1;
        let part_env = new_env(Some(env.clone()), EnvKind::Part, file);
        let result = self.eval_block(body, &part_env, false)?;
        let Some(value) = result.value else {
            return Err(LingError::new("NO_GEOMETRY", "part 中没有可用的几何结果。")
                .with_hint("part 最后需要一个几何表达式（box、union、subtract 等）。")
                .with_loc(node.loc.clone()));
        };
        if !matches!(value, Value::Solid(_)) {
            return Err(LingError::new(
                "NOT_A_SOLID",
                format!("part 的结果必须是三维实体，但得到{}。", value.describe()),
            )
            .with_hint("请确保最后一条几何表达式返回实体；二维截面需要先 extrude/revolve。")
            .with_loc(node.loc.clone()));
        }
        Ok(value)
    }

    fn eval_param_form(&mut self, node: &Node, env: &EnvRef) -> Result<Value, LingError> {
        let spec = parse_param_form(node)?;
        let (kind, _) = env_info(env);
        let is_top = matches!(kind, EnvKind::Root | EnvKind::Part);
        let value = if is_top && self.state.overrides.contains_key(&spec.name) {
            let value = self.state.overrides.get(&spec.name).unwrap().clone();
            self.state.applied_overrides.insert(spec.name.clone());
            value
        } else {
            self.eval_expr(&spec.default, env)?
        };
        env_define(env, spec.name.clone(), value.clone());
        if is_top {
            let scope = if kind == EnvKind::Root {
                "root"
            } else {
                "part"
            };
            self.state
                .params
                .retain(|p| !(p.name == spec.name && p.scope == scope));
            self.state.params.push(ParamRecord {
                name: spec.name.clone(),
                value: value.clone(),
                description: if spec.description.is_empty() {
                    None
                } else {
                    Some(spec.description.clone())
                },
                scope,
                component: None,
            });
        }
        Ok(value)
    }

    fn eval_define(&mut self, node: &Node, env: &EnvRef) -> Result<Value, LingError> {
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
        let value = self.eval_expr(&items[2], env)?;
        env_define(env, name.to_string(), value.clone());
        Ok(value)
    }

    fn eval_component(&mut self, node: &Node, env: &EnvRef) -> Result<Value, LingError> {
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
        let body: Vec<Node> = items[2..].to_vec();
        let mut params: Vec<ParamSpec> = Vec::new();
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
        let component = Component {
            name: name.to_string(),
            params,
            body,
            closure: Rc::downgrade(env),
            file: env_info(env).1,
            loc: node.loc.clone(),
        };
        env_define(env, name.to_string(), Value::Component(Rc::new(component)));
        Ok(Value::Null)
    }

    fn eval_use(&mut self, node: &Node, env: &EnvRef) -> Result<Value, LingError> {
        let items = node.list().unwrap_or(&[]);
        if items.len() != 2 {
            return Err(LingError::new(
                "USE_SYNTAX",
                "use 的写法是 (use \"路径\")，例如 (use \"std\")。",
            )
            .with_hint("标准库请写 (use \"std\")。")
            .with_loc(node.loc.clone()));
        }
        let spec_value = self.eval_expr(&items[1], env)?;
        let Value::Str(spec) = spec_value else {
            return Err(LingError::new(
                "TYPE_ERROR",
                format!("use 需要字符串路径，但得到{}。", spec_value.describe()),
            )
            .with_hint("例如：(use \"std\")。")
            .with_loc(items[1].loc.clone()));
        };
        let from_file = env_info(env).1;
        let loaded = self
            .loader
            .load(&spec, from_file.as_deref())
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
        let result = self.eval_block(&loaded.forms, env, false);
        self.file_stack.pop();
        result?;
        Ok(Value::Null)
    }

    fn eval_color(&mut self, node: &Node, env: &EnvRef) -> Result<Value, LingError> {
        let items = node.list().unwrap_or(&[]);
        if items.len() != 2 {
            return Err(LingError::new(
                "COLOR_SYNTAX",
                "color 的写法是 (color \"#RRGGBB\") 或 (color #RRGGBB)。",
            )
            .with_hint(format!(
                "也可以使用常用颜色名：{} 等。",
                color_names()
                    .into_iter()
                    .take(12)
                    .collect::<Vec<_>>()
                    .join("、")
            ))
            .with_loc(node.loc.clone()));
        }
        let raw = self.eval_expr(&items[1], env)?;
        let Value::Str(raw) = raw else {
            return Err(LingError::new(
                "TYPE_ERROR",
                format!("color 需要颜色字符串，但得到{}。", raw.describe()),
            )
            .with_hint("例如：(color \"#ff7f50\") 或 (color #ff7f50)。")
            .with_loc(items[1].loc.clone()));
        };
        let Some(color) = normalize_color(&raw) else {
            return Err(
                LingError::new("INVALID_COLOR", format!("无法识别颜色 '{raw}'。"))
                    .with_hint(format!(
                        "请使用 #RGB/#RRGGBB，或以下名称：{}。",
                        color_names().join("、")
                    ))
                    .with_loc(items[1].loc.clone()),
            );
        };
        self.state.color = Some(color);
        Ok(Value::Null)
    }

    fn eval_assert(&mut self, node: &Node, env: &EnvRef) -> Result<Value, LingError> {
        let items = node.list().unwrap_or(&[]);
        if items.len() < 2 || items.len() > 3 {
            return Err(LingError::new(
                "ASSERT_SYNTAX",
                "assert 的写法是 (assert 条件) 或 (assert 条件 \"失败说明\")。",
            )
            .with_loc(node.loc.clone()));
        }
        let cond = self.eval_expr(&items[1], env)?;
        if cond.is_truthy() {
            return Ok(Value::Null);
        }
        let message = if let Some(msg_node) = items.get(2) {
            let msg = self.eval_expr(msg_node, env)?;
            match msg {
                Value::Str(s) => s,
                other => other.describe(),
            }
        } else {
            String::new()
        };
        let text = if message.is_empty() {
            "模型断言失败。".to_string()
        } else {
            format!("模型断言失败：{message}")
        };
        Err(LingError::new("ASSERTION_FAILED", text)
            .with_hint("这是模型自检条件没有通过。请调整参数，或查看条件表达式中的约束。")
            .with_loc(node.loc.clone()))
    }

    fn call_component(
        &mut self,
        component: &Rc<Component>,
        node: &Node,
        env: &EnvRef,
    ) -> Result<Value, LingError> {
        let args = self.split_and_eval_args(node, env)?;
        let loc = &node.loc;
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
            .with_loc(loc.clone()));
        }
        let mut overrides: HashMap<String, Value> = HashMap::new();
        for (i, value) in args.pos.into_iter().enumerate() {
            overrides.insert(component.params[i].name.clone(), value);
        }
        for (key, value) in args.kw {
            if !component.params.iter().any(|p| p.name == key) {
                let names: Vec<String> = component.params.iter().map(|p| p.name.clone()).collect();
                let suggestion = suggest(&key, names.iter().map(|s| s.as_str()));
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
                .with_loc(loc.clone()));
            }
            if overrides.contains_key(&key) {
                return Err(LingError::new(
                    "DUPLICATE_ARG",
                    format!(
                        "组件 {} 的参数 '{}' 被重复赋值（位置参数和关键字参数各一次）。",
                        component.name, key
                    ),
                )
                .with_hint("每个参数只赋值一次。")
                .with_loc(loc.clone()));
            }
            overrides.insert(key, value);
        }

        let Some(closure) = component.closure.upgrade() else {
            return Err(LingError::new(
                "COMPONENT_SCOPE",
                format!("组件 {} 的定义作用域已经失效。", component.name),
            )
            .with_loc(loc.clone()));
        };
        let child = new_env(
            Some(closure),
            EnvKind::Component,
            component.file.clone().or_else(|| env_info(env).1),
        );
        let caller_kind = env_info(env).0;
        let mut bound: Vec<ParamRecord> = Vec::new();
        for param in &component.params {
            let value = if let Some(value) = overrides.get(&param.name) {
                value.clone()
            } else if matches!(caller_kind, EnvKind::Root | EnvKind::Part)
                && self.state.overrides.contains_key(&param.name)
            {
                let value = self.state.overrides.get(&param.name).unwrap().clone();
                self.state.applied_overrides.insert(param.name.clone());
                value
            } else {
                self.eval_expr(&param.default, &child)?
            };
            env_define(&child, param.name.clone(), value.clone());
            bound.push(ParamRecord {
                name: param.name.clone(),
                value,
                description: if param.description.is_empty() {
                    None
                } else {
                    Some(param.description.clone())
                },
                scope: "component",
                component: Some(component.name.clone()),
            });
        }

        if caller_kind == EnvKind::Root {
            self.state.component_calls.push(ComponentCall {
                name: component.name.clone(),
                params: bound.clone(),
            });
        }

        if self.call_stack.len() >= 64 {
            return Err(LingError::new(
                "RECURSION_LIMIT",
                format!("组件调用嵌套超过 64 层（最后调用：{}）。", component.name),
            )
            .with_hint("检查组件是否递归调用自己，或拆分为更少的层级。")
            .with_loc(loc.clone()));
        }
        self.call_stack.push(component.name.clone());
        let result = self.eval_block(&component.body, &child, true);
        self.call_stack.pop();
        match result {
            Ok(result) => Ok(result.value.unwrap_or(Value::Null)),
            Err(err) => Err(err),
        }
    }
}

fn parse_param_form(node: &Node) -> Result<ParamSpec, LingError> {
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
    if items.len() > 4 {
        return Err(
            LingError::new("PARAM_SYNTAX", format!("param '{name}' 的参数过多。"))
                .with_hint("param 只接受：名称、默认值、可选描述字符串。")
                .with_loc(node.loc.clone()),
        );
    }
    let description = if let Some(desc_node) = items.get(3) {
        match &desc_node.kind {
            NodeKind::Str(s) => s.clone(),
            _ => {
                return Err(LingError::new(
                    "PARAM_SYNTAX",
                    format!("param '{name}' 的描述必须是字符串。"),
                )
                .with_hint("例如：(param width 100 \"宽度，单位 mm\")。")
                .with_loc(desc_node.loc.clone()))
            }
        }
    } else {
        String::new()
    };
    Ok(ParamSpec {
        name: name.to_string(),
        default: items[2].clone(),
        description,
        loc: node.loc.clone(),
    })
}
