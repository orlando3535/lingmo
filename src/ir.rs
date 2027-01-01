use std::collections::HashSet;
use std::fmt::Write as _;
use std::path::PathBuf;

use serde_json::{json, Value as JsonValue};
use sha2::{Digest, Sha256};

use crate::dimension::{Dim, NumberUnit};
use crate::error::Loc;
use crate::value::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Type {
    Number,
    Bool,
    Str,
    Vector,
    Solid,
    Section,
    Null,
    Any,
}

impl Type {
    pub fn describe(self) -> &'static str {
        match self {
            Type::Number => "数字",
            Type::Bool => "布尔值",
            Type::Str => "字符串",
            Type::Vector => "向量",
            Type::Solid => "三维实体",
            Type::Section => "二维截面",
            Type::Null => "空值",
            Type::Any => "任意/未知类型",
        }
    }

    pub fn is_geometry(self) -> bool {
        matches!(self, Type::Solid | Type::Section | Type::Any)
    }
}

/// A node in the compiled feature graph.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct NodeId(pub u32);

impl NodeId {
    pub fn index(self) -> usize {
        self.0 as usize
    }
}

/// Ling 2 feature-graph IR.
///
/// The graph is a pure, lazy, content-addressed DAG. `Seq` carries ordered
/// effects (assertions); `Select` makes `if` lazy. Every node has a structural
/// hash so the engine can memoize evaluated nodes across builds and sessions.
#[derive(Clone)]
pub enum NodeKind {
    Const(Value),
    Vector(Vec<NodeId>),
    Op {
        name: String,
        pos: Vec<NodeId>,
        kw: Vec<(String, NodeId)>,
    },
    Select {
        cond: NodeId,
        then: NodeId,
        else_: Option<NodeId>,
    },
    Assert {
        cond: NodeId,
        message: Option<NodeId>,
    },
    Seq {
        first: NodeId,
        second: NodeId,
    },
    /// Function parameter leaf; resolves against the active call frame.
    Param(usize),
    /// First-class reference to a function in `Program::functions`.
    FunctionRef(usize),
    /// A closure value: function ID plus capture sources (None = unused slot).
    Closure {
        function: usize,
        captures: Vec<Option<NodeId>>,
    },
    /// Direct named function call.
    Call {
        function: usize,
        args: Vec<NodeId>,
    },
    /// First-class call through a value that evaluates to a function.
    Apply {
        callee: NodeId,
        args: Vec<NodeId>,
    },
}

#[derive(Clone)]
pub struct FunctionDef {
    pub name: String,
    pub params: Vec<String>,
    /// Number of captured frame values appended after explicit parameters.
    pub capture_count: usize,
    pub body: NodeId,
}

#[derive(Clone)]
pub struct Node {
    pub kind: NodeKind,
    pub loc: Loc,
    pub hash: String,
    /// Whether this node's value may be stored in the cross-build NodeCache.
    /// Nodes that depend on function parameters or function calls are excluded.
    pub cacheable: bool,
    pub ty: Type,
    /// Resolved Length/Angle dimension (filled by the dimension pass).
    pub dim: Dim,
    /// Unit suffix of a numeric literal, preserved for static unit inference.
    pub unit: Option<NumberUnit>,
    /// For Op nodes: whether each positional/keyword argument was written as a
    /// direct numeric literal. Used to infer unitless scalar factors.
    pub arg_literals: Vec<bool>,
}

#[derive(Clone)]
pub struct ParamBinding {
    pub name: String,
    pub node: NodeId,
    pub description: Option<String>,
    /// Symmetric engineering tolerance (±, in millimetres) declared with :tol.
    pub tolerance: Option<f64>,
    pub scope: &'static str,
    pub component: Option<String>,
}

#[derive(Clone)]
pub struct ComponentCallBinding {
    pub name: String,
    pub params: Vec<ParamBinding>,
}

#[derive(Clone)]
pub struct Program {
    pub nodes: Vec<Node>,
    pub root: Option<NodeId>,
    pub params: Vec<ParamBinding>,
    pub component_calls: Vec<ComponentCallBinding>,
    pub functions: Vec<FunctionDef>,
    pub name: Option<String>,
    pub color: Option<NodeId>,
    pub dependencies: Vec<(PathBuf, String)>,
    pub applied_overrides: HashSet<String>,
}

fn hash_parts(parts: &[&str]) -> String {
    let mut hasher = Sha256::new();
    for part in parts {
        hasher.update((part.len() as u64).to_le_bytes());
        hasher.update(part.as_bytes());
    }
    let full = hasher.finalize();
    let mut out = String::with_capacity(32);
    for byte in &full[..16] {
        let _ = write!(out, "{byte:02x}");
    }
    out
}

pub fn node_hash(kind: &NodeKind, node_hashes: &[String]) -> String {
    match kind {
        NodeKind::Const(value) => hash_parts(&[
            "const",
            &serde_json::to_string(&value.to_json()).unwrap_or_default(),
        ]),
        NodeKind::Vector(items) => {
            let mut parts = vec!["vector".to_string()];
            parts.extend(items.iter().map(|id| id_of(*id, node_hashes)));
            hash_strings(&parts)
        }
        NodeKind::Op { name, pos, kw } => {
            let mut parts = vec!["op".to_string(), name.clone()];
            parts.extend(pos.iter().map(|id| id_of(*id, node_hashes)));
            let mut kw_sorted = kw.clone();
            kw_sorted.sort_by(|a, b| a.0.cmp(&b.0));
            for (key, value) in kw_sorted {
                parts.push(format!(":{}", key));
                parts.push(id_of(value, node_hashes));
            }
            hash_strings(&parts)
        }
        NodeKind::Select { cond, then, else_ } => {
            let mut parts = vec!["select".to_string(), id_of(*cond, node_hashes)];
            parts.push(id_of(*then, node_hashes));
            parts.push(match else_ {
                Some(id) => id_of(*id, node_hashes),
                None => "<none>".to_string(),
            });
            hash_strings(&parts)
        }
        NodeKind::Assert { cond, message } => {
            let mut parts = vec!["assert".to_string(), id_of(*cond, node_hashes)];
            parts.push(match message {
                Some(id) => id_of(*id, node_hashes),
                None => "<none>".to_string(),
            });
            hash_strings(&parts)
        }
        NodeKind::Seq { first, second } => hash_strings(&[
            "seq".to_string(),
            id_of(*first, node_hashes),
            id_of(*second, node_hashes),
        ]),
        NodeKind::Param(index) => hash_parts(&["param", &index.to_string()]),
        NodeKind::FunctionRef(function) => hash_parts(&["function", &function.to_string()]),
        NodeKind::Closure { function, captures } => {
            let mut parts = vec!["closure".to_string(), function.to_string()];
            for capture in captures {
                parts.push(match capture {
                    Some(id) => id_of(*id, node_hashes),
                    None => "<none>".to_string(),
                });
            }
            hash_strings(&parts)
        }
        NodeKind::Call { function, args } => {
            let mut parts = vec!["call".to_string(), function.to_string()];
            parts.extend(args.iter().map(|id| id_of(*id, node_hashes)));
            hash_strings(&parts)
        }
        NodeKind::Apply { callee, args } => {
            let mut parts = vec!["apply".to_string(), id_of(*callee, node_hashes)];
            parts.extend(args.iter().map(|id| id_of(*id, node_hashes)));
            hash_strings(&parts)
        }
    }
}

fn id_of(id: NodeId, hashes: &[String]) -> String {
    hashes
        .get(id.index())
        .cloned()
        .unwrap_or_else(|| "<missing>".to_string())
}

fn hash_strings(parts: &[String]) -> String {
    let refs: Vec<&str> = parts.iter().map(|s| s.as_str()).collect();
    hash_parts(&refs)
}

pub fn format_node(kind: &NodeKind) -> String {
    match kind {
        NodeKind::Const(value) => format!("const {}", value.describe()),
        NodeKind::Vector(items) => format!(
            "vector [{}]",
            items
                .iter()
                .map(|id| id.0.to_string())
                .collect::<Vec<_>>()
                .join(", ")
        ),
        NodeKind::Op { name, pos, kw } => {
            let mut out = name.clone();
            for id in pos {
                let _ = write!(out, " #{}", id.0);
            }
            for (key, id) in kw {
                let _ = write!(out, " :{} #{}", key, id.0);
            }
            out
        }
        NodeKind::Select { cond, then, else_ } => format!(
            "select #{} ? #{} : {}",
            cond.0,
            then.0,
            else_
                .map(|id| format!("#{}", id.0))
                .unwrap_or_else(|| "null".to_string())
        ),
        NodeKind::Assert { cond, message } => format!(
            "assert #{} {}",
            cond.0,
            message
                .map(|id| format!("#{}", id.0))
                .unwrap_or_else(|| "".to_string())
        ),
        NodeKind::Seq { first, second } => format!("seq #{} ; #{}", first.0, second.0),
        NodeKind::Param(index) => format!("param[{index}]"),
        NodeKind::FunctionRef(function) => format!("function @{function}"),
        NodeKind::Closure { function, captures } => {
            format!("closure @{function} ({} captures)", captures.len())
        }
        NodeKind::Call { function, args } => format!(
            "call @{function}({})",
            args.iter()
                .map(|id| id.0.to_string())
                .collect::<Vec<_>>()
                .join(", ")
        ),
        NodeKind::Apply { callee, args } => format!(
            "apply #{} ({})",
            callee.0,
            args.iter()
                .map(|id| id.0.to_string())
                .collect::<Vec<_>>()
                .join(", ")
        ),
    }
}

impl Program {
    pub fn node(&self, id: NodeId) -> &Node {
        &self.nodes[id.index()]
    }

    /// JSON representation for `lingmo ir` and diagnostics.
    pub fn to_json(&self) -> JsonValue {
        let nodes: Vec<JsonValue> = self
            .nodes
            .iter()
            .enumerate()
            .map(|(id, node)| {
                let kind = match &node.kind {
                    NodeKind::Const(value) => json!({ "kind": "const", "value": value.to_json() }),
                    NodeKind::Vector(items) => json!({
                        "kind": "vector",
                        "items": items.iter().map(|id| id.0).collect::<Vec<_>>()
                    }),
                    NodeKind::Op { name, pos, kw } => json!({
                        "kind": "op",
                        "name": name,
                        "pos": pos.iter().map(|id| id.0).collect::<Vec<_>>(),
                        "kw": kw.iter().map(|(k, id)| json!({ "name": k, "node": id.0 })).collect::<Vec<_>>()
                    }),
                    NodeKind::Select { cond, then, else_ } => json!({
                        "kind": "select",
                        "cond": cond.0,
                        "then": then.0,
                        "else": else_.map(|id| id.0)
                    }),
                    NodeKind::Assert { cond, message } => json!({
                        "kind": "assert",
                        "cond": cond.0,
                        "message": message.map(|id| id.0)
                    }),
                    NodeKind::Seq { first, second } => json!({
                        "kind": "seq",
                        "first": first.0,
                        "second": second.0
                    }),
                    NodeKind::Param(index) => json!({ "kind": "param", "index": index }),
                    NodeKind::FunctionRef(function) => {
                        json!({ "kind": "function-ref", "function": function })
                    }
                    NodeKind::Closure { function, captures } => json!({
                        "kind": "closure",
                        "function": function,
                        "captures": captures.iter().map(|id| id.map(|id| id.0)).collect::<Vec<_>>()
                    }),
                    NodeKind::Call { function, args } => json!({
                        "kind": "call",
                        "function": function,
                        "args": args.iter().map(|id| id.0).collect::<Vec<_>>()
                    }),
                    NodeKind::Apply { callee, args } => json!({
                        "kind": "apply",
                        "callee": callee.0,
                        "args": args.iter().map(|id| id.0).collect::<Vec<_>>()
                    }),
                };
                json!({
                    "id": id,
                    "hash": node.hash,
                    "cacheable": node.cacheable,
                    "type": node.ty.describe(),
                    "dimension": node.dim.describe(),
                    "unit": node.unit.map(|unit| unit.describe()),
                    "loc": { "file": node.loc.file, "line": node.loc.line, "col": node.loc.col },
                    "summary": format_node(&node.kind),
                    "node": kind
                })
            })
            .collect();
        json!({
            "language": "Ling 2",
            "irVersion": 2,
            "root": self.root.map(|id| id.0),
            "name": self.name,
            "params": self.params.iter().map(|p| json!({
                "name": p.name,
                "node": p.node.0,
                "description": p.description,
                "tolerance": p.tolerance,
                "scope": p.scope,
                "component": p.component
            })).collect::<Vec<_>>(),
            "dependencies": self.dependencies.iter().map(|(path, hash)| json!({
                "file": path.to_string_lossy(),
                "hash": hash
            })).collect::<Vec<_>>(),
            "functions": self.functions.iter().map(|f| json!({
                "name": f.name,
                "params": f.params,
                "captureCount": f.capture_count,
                "body": f.body.0
            })).collect::<Vec<_>>(),
            "nodes": nodes
        })
    }
}
