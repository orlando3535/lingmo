//! Length/Angle dimension inference for Ling 2.
//!
//! Unitless numeric literals and parameters are flexible: constraints from
//! geometry operations, math operations and explicit unit suffixes infer their
//! dimension. Concrete dimensions are exponents of Length (L) and Angle (A),
//! so `(* 2mm 3mm)` is `L^2` rather than silently losing the unit.

use crate::error::{LingError, Loc};
use crate::ir::{Node, NodeId, NodeKind, Program, Type};
use crate::value::Value;

/// Unit information preserved from a numeric literal (or supplied by the host).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NumberUnit {
    /// No suffix: infer the dimension from context (common CAD convention).
    Unspecified,
    Scalar,
    Length,
    Angle,
}

impl NumberUnit {
    pub fn describe(self) -> &'static str {
        match self {
            NumberUnit::Unspecified => "未指定单位",
            NumberUnit::Scalar => "无量纲",
            NumberUnit::Length => "长度",
            NumberUnit::Angle => "角度",
        }
    }
}

/// Exponents of the base dimensions. Length is stored in mm, angle in degrees
/// at runtime; the exponents describe the *dimension*, not the value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Exponents {
    pub length: i32,
    pub angle: i32,
}

impl Exponents {
    pub const ZERO: Self = Self {
        length: 0,
        angle: 0,
    };
    pub const LENGTH: Self = Self {
        length: 1,
        angle: 0,
    };
    pub const ANGLE: Self = Self {
        length: 0,
        angle: 1,
    };

    pub const fn new(length: i32, angle: i32) -> Self {
        Self { length, angle }
    }

    pub fn add(self, other: Self) -> Self {
        Self {
            length: self.length + other.length,
            angle: self.angle + other.angle,
        }
    }

    pub fn sub(self, other: Self) -> Self {
        Self {
            length: self.length - other.length,
            angle: self.angle - other.angle,
        }
    }

    pub fn is_zero(self) -> bool {
        self.length == 0 && self.angle == 0
    }
}

/// A final, resolved dimension stored on an IR node.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Dim {
    /// Not a numeric/vector value.
    None,
    /// Unknown (the checker deliberately did not constrain this value).
    Any,
    Known(Exponents),
}

impl Dim {
    pub fn describe(self) -> String {
        match self {
            Dim::None => "非数值".to_string(),
            Dim::Any => "未知维度".to_string(),
            Dim::Known(exp) => describe_exponents(exp),
        }
    }
}

fn describe_exponents(exp: Exponents) -> String {
    if exp.is_zero() {
        return "无量纲".to_string();
    }
    if exp == Exponents::LENGTH {
        return "长度 (L)".to_string();
    }
    if exp == Exponents::ANGLE {
        return "角度 (A)".to_string();
    }
    let mut parts = Vec::new();
    if exp.length != 0 {
        parts.push(exponent("L", exp.length));
    }
    if exp.angle != 0 {
        parts.push(exponent("A", exp.angle));
    }
    parts.join("·")
}

fn exponent(symbol: &str, n: i32) -> String {
    if n == 1 {
        symbol.to_string()
    } else {
        format!("{symbol}^{n}")
    }
}

/// An expression in the dimension solver. Variables are unified during the
/// pass; `Any` is a deliberate wildcard that suppresses further checking.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DimExpr {
    Known(Exponents),
    Var(usize),
    Any,
}

#[derive(Clone, Copy, Debug)]
enum Term {
    Known(Exponents),
    Any,
    Var(usize),
}

#[derive(Clone, Copy, Debug)]
struct DimConflict {
    left: Exponents,
    right: Exponents,
}

struct DimSolver {
    parent: Vec<usize>,
    value: Vec<Option<Exponents>>,
}

impl DimSolver {
    fn new() -> Self {
        Self {
            parent: Vec::new(),
            value: Vec::new(),
        }
    }

    fn new_var(&mut self) -> DimExpr {
        let id = self.parent.len();
        self.parent.push(id);
        self.value.push(None);
        DimExpr::Var(id)
    }

    fn find(&mut self, mut id: usize) -> usize {
        let mut root = id;
        while self.parent[root] != root {
            root = self.parent[root];
        }
        while self.parent[id] != id {
            let next = self.parent[id];
            self.parent[id] = root;
            id = next;
        }
        root
    }

    fn resolve(&mut self, expr: DimExpr) -> Term {
        match expr {
            DimExpr::Known(exp) => Term::Known(exp),
            DimExpr::Any => Term::Any,
            DimExpr::Var(id) => {
                let root = self.find(id);
                match self.value[root] {
                    Some(exp) => Term::Known(exp),
                    None => Term::Var(root),
                }
            }
        }
    }

    fn bind_var_known(&mut self, id: usize, exp: Exponents) {
        let root = self.find(id);
        if self.value[root].is_none() {
            self.value[root] = Some(exp);
        }
    }

    fn unify(&mut self, a: DimExpr, b: DimExpr) -> Result<(), DimConflict> {
        match (self.resolve(a), self.resolve(b)) {
            (Term::Any, _) | (_, Term::Any) => Ok(()),
            (Term::Known(x), Term::Known(y)) => {
                if x == y {
                    Ok(())
                } else {
                    Err(DimConflict { left: x, right: y })
                }
            }
            (Term::Known(x), Term::Var(id)) => {
                self.bind_var_known(id, x);
                Ok(())
            }
            (Term::Var(id), Term::Known(y)) => {
                self.bind_var_known(id, y);
                Ok(())
            }
            (Term::Var(x), Term::Var(y)) => {
                if x != y {
                    self.parent[y] = x;
                }
                Ok(())
            }
        }
    }

    fn finalize(&mut self, expr: DimExpr) -> Dim {
        match self.resolve(expr) {
            Term::Known(exp) => Dim::Known(exp),
            Term::Any => Dim::Any,
            // A completely unconstrained unitless value is dimensionless.
            Term::Var(_) => Dim::Known(Exponents::ZERO),
        }
    }
}

fn unit_conflict(context: &str, left: Exponents, right: Exponents, loc: &Loc) -> LingError {
    LingError::new(
        "UNIT_MISMATCH",
        format!(
            "{context}要求维度一致，但 {} 与 {} 不同。",
            describe_exponents(left),
            describe_exponents(right)
        ),
    )
    .with_hint("长度使用 mm/cm/m/um/in/ft，角度使用 deg/rad；未写单位的数字会按上下文推断。")
    .with_loc(loc.clone())
}

fn unit_expected(what: &str, expected: Exponents, actual: Exponents, loc: &Loc) -> LingError {
    LingError::new(
        "UNIT_MISMATCH",
        format!(
            "{what}需要{}，但得到{}。",
            describe_exponents(expected),
            describe_exponents(actual)
        ),
    )
    .with_hint("长度使用 mm/cm/m/um/in/ft，角度使用 deg/rad；未写单位的数字会按上下文推断。")
    .with_loc(loc.clone())
}

struct InferCtx<'a> {
    nodes: &'a [Node],
    dims: &'a [Option<DimExpr>],
    solver: &'a mut DimSolver,
}

impl<'a> InferCtx<'a> {
    fn dim(&self, id: NodeId) -> Option<DimExpr> {
        self.dims.get(id.index()).copied().flatten()
    }

    fn ty(&self, id: NodeId) -> Type {
        self.nodes
            .get(id.index())
            .map(|node| node.ty)
            .unwrap_or(Type::Any)
    }

    fn is_numeric_node(&self, id: NodeId) -> bool {
        matches!(self.ty(id), Type::Number | Type::Vector)
    }

    fn require_known(
        &mut self,
        id: NodeId,
        expected: Exponents,
        what: &str,
        loc: &Loc,
    ) -> Result<(), LingError> {
        let Some(dim) = self.dim(id) else {
            return Ok(());
        };
        if let Err(conflict) = self.solver.unify(dim, DimExpr::Known(expected)) {
            let actual = if conflict.left == expected {
                conflict.right
            } else {
                conflict.left
            };
            return Err(unit_expected(what, expected, actual, loc));
        }
        Ok(())
    }

    fn unify(&mut self, a: DimExpr, b: DimExpr, context: &str, loc: &Loc) -> Result<(), LingError> {
        self.solver
            .unify(a, b)
            .map_err(|conflict| unit_conflict(context, conflict.left, conflict.right, loc))
    }
}

pub fn infer_program(program: &mut Program) -> Result<(), LingError> {
    let mut solver = DimSolver::new();
    let mut dims: Vec<Option<DimExpr>> = Vec::with_capacity(program.nodes.len());
    for node in &program.nodes {
        let dim = {
            let mut ctx = InferCtx {
                nodes: &program.nodes,
                dims: &dims,
                solver: &mut solver,
            };
            infer_node(node, &mut ctx)?
        };
        dims.push(dim);
    }
    for (node, dim) in program.nodes.iter_mut().zip(dims) {
        node.dim = match dim {
            None => Dim::None,
            Some(expr) => solver.finalize(expr),
        };
    }
    Ok(())
}

fn infer_node(node: &Node, ctx: &mut InferCtx) -> Result<Option<DimExpr>, LingError> {
    match &node.kind {
        NodeKind::Const(value) => match value {
            Value::Number(_) => Ok(Some(match node.unit {
                Some(NumberUnit::Length) => DimExpr::Known(Exponents::LENGTH),
                Some(NumberUnit::Angle) => DimExpr::Known(Exponents::ANGLE),
                Some(NumberUnit::Scalar) => DimExpr::Known(Exponents::ZERO),
                Some(NumberUnit::Unspecified) | None => ctx.solver.new_var(),
            })),
            Value::Vector(_) => Ok(Some(ctx.solver.new_var())),
            _ => Ok(None),
        },
        NodeKind::Vector(items) => {
            let dim = ctx.solver.new_var();
            for item in items {
                if let Some(child) = ctx.dim(*item) {
                    ctx.unify(child, dim, "向量的元素", &node.loc)?;
                }
            }
            Ok(Some(dim))
        }
        NodeKind::Op { name, pos, kw } => infer_op(node, name, pos, kw, ctx),
        NodeKind::Select { then, else_, .. } => {
            let then_dim = ctx.dim(*then);
            let else_dim = else_.and_then(|id| ctx.dim(id));
            if let (Some(a), Some(b)) = (then_dim, else_dim) {
                ctx.unify(a, b, "if 的两个分支", &node.loc)?;
                Ok(Some(a))
            } else if matches!(node.ty, Type::Number | Type::Vector) {
                Ok(Some(DimExpr::Any))
            } else {
                Ok(None)
            }
        }
        NodeKind::Assert { .. } => Ok(None),
        NodeKind::Seq { second, .. } => Ok(ctx.dim(*second)),
        NodeKind::Param(_)
        | NodeKind::FunctionRef(_)
        | NodeKind::Closure { .. }
        | NodeKind::Call { .. }
        | NodeKind::Apply { .. } => Ok(Some(DimExpr::Any)),
    }
}

/* ---------------------------- argument helpers ---------------------------- */

fn kw_ids<'a>(
    kw: &'a [(String, NodeId)],
    names: &'a [&'a str],
) -> impl Iterator<Item = (&'a str, NodeId)> + 'a {
    kw.iter()
        .filter(move |(key, _)| names.iter().any(|name| name == key))
        .map(|(key, id)| (key.as_str(), *id))
}

fn kw_id(kw: &[(String, NodeId)], names: &[&str]) -> Option<NodeId> {
    kw.iter()
        .find(|(key, _)| names.iter().any(|name| name == key))
        .map(|(_, id)| *id)
}

fn require_pos(
    ctx: &mut InferCtx,
    pos: &[NodeId],
    index: usize,
    expected: Exponents,
    what: &str,
    loc: &Loc,
) -> Result<(), LingError> {
    if let Some(id) = pos.get(index) {
        ctx.require_known(*id, expected, what, loc)?;
    }
    Ok(())
}

fn require_kws(
    ctx: &mut InferCtx,
    kw: &[(String, NodeId)],
    names: &[&str],
    expected: Exponents,
    what_prefix: &str,
    loc: &Loc,
) -> Result<(), LingError> {
    for (name, id) in kw_ids(kw, names) {
        ctx.require_known(id, expected, &format!("{what_prefix} :{name}"), loc)?;
    }
    Ok(())
}

fn require_numeric_pos(
    ctx: &mut InferCtx,
    pos: &[NodeId],
    expected: Exponents,
    what: &str,
    loc: &Loc,
) -> Result<(), LingError> {
    for id in pos {
        if ctx.is_numeric_node(*id) {
            ctx.require_known(*id, expected, what, loc)?;
        }
    }
    Ok(())
}

fn unify_pos_dims(
    ctx: &mut InferCtx,
    pos: &[NodeId],
    context: &str,
    loc: &Loc,
) -> Result<Option<DimExpr>, LingError> {
    let mut result = None;
    for id in pos {
        if let Some(dim) = ctx.dim(*id) {
            if let Some(first) = result {
                ctx.unify(first, dim, context, loc)?;
            } else {
                result = Some(dim);
            }
        }
    }
    Ok(result)
}

/* ------------------------------ multiplication ----------------------------- */

fn combine_mul(
    solver: &mut DimSolver,
    a: DimExpr,
    a_literal: bool,
    b: DimExpr,
    b_literal: bool,
) -> DimExpr {
    match (solver.resolve(a), solver.resolve(b)) {
        (Term::Any, _) | (_, Term::Any) => DimExpr::Any,
        (Term::Known(x), Term::Known(y)) => DimExpr::Known(x.add(y)),
        (Term::Known(x), Term::Var(v)) => {
            if x.is_zero() {
                DimExpr::Var(v)
            } else {
                // A dimensioned factor times an unknown factor: default the
                // unknown factor to dimensionless, which is the CAD convention.
                solver.bind_var_known(v, Exponents::ZERO);
                DimExpr::Known(x)
            }
        }
        (Term::Var(v), Term::Known(y)) => {
            if y.is_zero() {
                DimExpr::Var(v)
            } else {
                solver.bind_var_known(v, Exponents::ZERO);
                DimExpr::Known(y)
            }
        }
        (Term::Var(x), Term::Var(y)) => {
            if a_literal && b_literal {
                solver.bind_var_known(x, Exponents::ZERO);
                solver.bind_var_known(y, Exponents::ZERO);
                DimExpr::Known(Exponents::ZERO)
            } else if a_literal {
                solver.bind_var_known(x, Exponents::ZERO);
                DimExpr::Var(y)
            } else if b_literal {
                solver.bind_var_known(y, Exponents::ZERO);
                DimExpr::Var(x)
            } else {
                DimExpr::Any
            }
        }
    }
}

fn combine_div(
    solver: &mut DimSolver,
    a: DimExpr,
    a_literal: bool,
    b: DimExpr,
    b_literal: bool,
) -> DimExpr {
    match (solver.resolve(a), solver.resolve(b)) {
        (Term::Any, _) | (_, Term::Any) => DimExpr::Any,
        (Term::Known(x), Term::Known(y)) => DimExpr::Known(x.sub(y)),
        (Term::Known(x), Term::Var(v)) => {
            solver.bind_var_known(v, Exponents::ZERO);
            DimExpr::Known(x)
        }
        (Term::Var(v), Term::Known(y)) => {
            if y.is_zero() {
                DimExpr::Var(v)
            } else {
                DimExpr::Any
            }
        }
        (Term::Var(x), Term::Var(y)) => {
            if a_literal && !b_literal {
                DimExpr::Any
            } else {
                solver.bind_var_known(y, Exponents::ZERO);
                DimExpr::Var(x)
            }
        }
    }
}

fn multiply_chain(solver: &mut DimSolver, operands: &[(Option<DimExpr>, bool)]) -> DimExpr {
    let mut iter = operands.iter();
    let Some((Some(first), first_lit)) = iter.next() else {
        return DimExpr::Any;
    };
    let mut acc = *first;
    let mut acc_lit = *first_lit;
    for (dim, lit) in iter {
        let Some(dim) = dim else {
            return DimExpr::Any;
        };
        acc = combine_mul(solver, acc, acc_lit, *dim, *lit);
        acc_lit = false;
        if matches!(acc, DimExpr::Any) {
            break;
        }
    }
    acc
}

fn divide_chain(solver: &mut DimSolver, operands: &[(Option<DimExpr>, bool)]) -> DimExpr {
    let mut iter = operands.iter();
    let Some((Some(first), first_lit)) = iter.next() else {
        return DimExpr::Any;
    };
    let mut acc = *first;
    let mut acc_lit = *first_lit;
    for (dim, lit) in iter {
        let Some(dim) = dim else {
            return DimExpr::Any;
        };
        acc = combine_div(solver, acc, acc_lit, *dim, *lit);
        acc_lit = false;
        if matches!(acc, DimExpr::Any) {
            break;
        }
    }
    acc
}

fn product_dimension(solver: &mut DimSolver, a: DimExpr, b: DimExpr) -> DimExpr {
    match (solver.resolve(a), solver.resolve(b)) {
        (Term::Known(x), Term::Known(y)) => DimExpr::Known(x.add(y)),
        _ => DimExpr::Any,
    }
}

/* ------------------------------- op inference ------------------------------ */

fn infer_op(
    node: &Node,
    name: &str,
    pos: &[NodeId],
    kw: &[(String, NodeId)],
    ctx: &mut InferCtx,
) -> Result<Option<DimExpr>, LingError> {
    let loc = &node.loc;
    let numeric_pos = pos.iter().filter(|id| ctx.is_numeric_node(**id)).count();

    match name {
        "box" | "square" => {
            let dims = if name == "box" { 3 } else { 2 };
            let what = format!("{name} 的尺寸");
            if let Some(id) = kw_id(kw, &["size"]) {
                ctx.require_known(id, Exponents::LENGTH, &format!("{name} 的 :size"), loc)?;
            }
            if pos.len() == 1 {
                ctx.require_known(pos[0], Exponents::LENGTH, &what, loc)?;
            } else if pos.len() == dims {
                for (i, id) in pos.iter().enumerate() {
                    ctx.require_known(
                        *id,
                        Exponents::LENGTH,
                        &format!("{name} 的 size[{i}]"),
                        loc,
                    )?;
                }
            }
            Ok(None)
        }
        "cylinder" | "cone" => {
            let what = name;
            require_pos(ctx, pos, 0, Exponents::LENGTH, &format!("{what} 的 h"), loc)?;
            require_pos(ctx, pos, 1, Exponents::LENGTH, &format!("{what} 的 r"), loc)?;
            require_pos(
                ctx,
                pos,
                2,
                Exponents::LENGTH,
                &format!("{what} 的 r2"),
                loc,
            )?;
            require_kws(ctx, kw, &["h", "height"], Exponents::LENGTH, what, loc)?;
            require_kws(
                ctx,
                kw,
                &["r", "radius", "r1"],
                Exponents::LENGTH,
                what,
                loc,
            )?;
            require_kws(ctx, kw, &["r2"], Exponents::LENGTH, what, loc)?;
            require_kws(ctx, kw, &["seg"], Exponents::ZERO, what, loc)?;
            Ok(None)
        }
        "sphere" | "circle" => {
            let what = name;
            require_pos(ctx, pos, 0, Exponents::LENGTH, &format!("{what} 的 r"), loc)?;
            require_kws(ctx, kw, &["r", "radius"], Exponents::LENGTH, what, loc)?;
            require_kws(ctx, kw, &["seg"], Exponents::ZERO, what, loc)?;
            Ok(None)
        }
        "torus" => {
            require_pos(ctx, pos, 0, Exponents::LENGTH, "torus 的 r", loc)?;
            require_pos(ctx, pos, 1, Exponents::LENGTH, "torus 的 r2", loc)?;
            require_kws(ctx, kw, &["r"], Exponents::LENGTH, "torus", loc)?;
            require_kws(ctx, kw, &["r2"], Exponents::LENGTH, "torus", loc)?;
            require_kws(ctx, kw, &["seg"], Exponents::ZERO, "torus", loc)?;
            Ok(None)
        }
        "poly" => {
            for (i, id) in pos.iter().enumerate() {
                ctx.require_known(*id, Exponents::LENGTH, &format!("poly 的顶点 #{i}"), loc)?;
            }
            Ok(None)
        }
        "extrude" => {
            require_pos(ctx, pos, 1, Exponents::LENGTH, "extrude 的 h", loc)?;
            require_kws(ctx, kw, &["h", "height"], Exponents::LENGTH, "extrude", loc)?;
            require_kws(ctx, kw, &["twist"], Exponents::ANGLE, "extrude", loc)?;
            require_kws(ctx, kw, &["scale"], Exponents::ZERO, "extrude", loc)?;
            require_kws(
                ctx,
                kw,
                &["div", "divisions"],
                Exponents::ZERO,
                "extrude",
                loc,
            )?;
            Ok(None)
        }
        "revolve" => {
            require_pos(ctx, pos, 1, Exponents::ANGLE, "revolve 的 angle", loc)?;
            require_kws(ctx, kw, &["angle", "a"], Exponents::ANGLE, "revolve", loc)?;
            require_kws(ctx, kw, &["seg"], Exponents::ZERO, "revolve", loc)?;
            Ok(None)
        }
        "move" | "rotate" | "scale" | "mirror" => {
            let expected = match name {
                "move" => Exponents::LENGTH,
                "rotate" => Exponents::ANGLE,
                "scale" | "mirror" => Exponents::ZERO,
                _ => unreachable!(),
            };
            require_numeric_pos(ctx, pos, expected, &format!("{name} 的变换参数"), loc)?;
            Ok(None)
        }
        "pattern" => {
            require_pos(ctx, pos, 1, Exponents::ZERO, "pattern 的 count", loc)?;
            require_pos(ctx, pos, 2, Exponents::LENGTH, "pattern 的 step", loc)?;
            require_kws(ctx, kw, &["count"], Exponents::ZERO, "pattern", loc)?;
            require_kws(ctx, kw, &["step"], Exponents::LENGTH, "pattern", loc)?;
            Ok(None)
        }
        "ring" => {
            require_kws(ctx, kw, &["count"], Exponents::ZERO, "ring", loc)?;
            require_kws(ctx, kw, &["radius"], Exponents::LENGTH, "ring", loc)?;
            require_kws(ctx, kw, &["angle"], Exponents::ANGLE, "ring", loc)?;
            Ok(None)
        }
        "slice" => {
            require_pos(ctx, pos, 1, Exponents::LENGTH, "slice 的 z", loc)?;
            require_kws(ctx, kw, &["z"], Exponents::LENGTH, "slice", loc)?;
            Ok(None)
        }
        "loft" => {
            require_kws(ctx, kw, &["z"], Exponents::LENGTH, "loft", loc)?;
            Ok(None)
        }
        "sweep" => Ok(None),
        "edge-ids" | "face-ids" | "variant" | "variant-tag" | "variant-field" => {
            Ok(Some(DimExpr::Any))
        }
        "hole" => {
            require_kws(ctx, kw, &["r", "radius"], Exponents::LENGTH, "hole", loc)?;
            require_kws(ctx, kw, &["depth", "h"], Exponents::LENGTH, "hole", loc)?;
            require_kws(ctx, kw, &["at"], Exponents::LENGTH, "hole", loc)?;
            require_kws(ctx, kw, &["axis"], Exponents::ZERO, "hole", loc)?;
            require_kws(ctx, kw, &["cbore"], Exponents::LENGTH, "hole", loc)?;
            require_kws(ctx, kw, &["seg"], Exponents::ZERO, "hole", loc)?;
            Ok(None)
        }
        "thread" => {
            require_kws(ctx, kw, &["r", "radius"], Exponents::LENGTH, "thread", loc)?;
            require_kws(ctx, kw, &["pitch"], Exponents::LENGTH, "thread", loc)?;
            require_kws(ctx, kw, &["depth", "h"], Exponents::LENGTH, "thread", loc)?;
            require_kws(ctx, kw, &["at"], Exponents::LENGTH, "thread", loc)?;
            require_kws(ctx, kw, &["axis"], Exponents::ZERO, "thread", loc)?;
            require_kws(ctx, kw, &["tooth"], Exponents::LENGTH, "thread", loc)?;
            require_kws(ctx, kw, &["seg"], Exponents::ZERO, "thread", loc)?;
            Ok(None)
        }
        "thread-rod" => {
            require_kws(
                ctx,
                kw,
                &["r", "radius"],
                Exponents::LENGTH,
                "thread-rod",
                loc,
            )?;
            require_kws(
                ctx,
                kw,
                &["length", "h", "height"],
                Exponents::LENGTH,
                "thread-rod",
                loc,
            )?;
            require_kws(ctx, kw, &["pitch"], Exponents::LENGTH, "thread-rod", loc)?;
            require_kws(ctx, kw, &["tooth"], Exponents::LENGTH, "thread-rod", loc)?;
            require_kws(ctx, kw, &["at"], Exponents::LENGTH, "thread-rod", loc)?;
            require_kws(ctx, kw, &["axis"], Exponents::ZERO, "thread-rod", loc)?;
            require_kws(ctx, kw, &["seg"], Exponents::ZERO, "thread-rod", loc)?;
            Ok(None)
        }
        "mate" => {
            require_kws(ctx, kw, &["from"], Exponents::LENGTH, "mate", loc)?;
            require_kws(ctx, kw, &["to"], Exponents::LENGTH, "mate", loc)?;
            require_kws(ctx, kw, &["axis"], Exponents::ZERO, "mate", loc)?;
            require_kws(ctx, kw, &["to-axis"], Exponents::ZERO, "mate", loc)?;
            require_kws(ctx, kw, &["roll"], Exponents::ANGLE, "mate", loc)?;
            Ok(None)
        }
        "fillet" => {
            require_pos(ctx, pos, 1, Exponents::LENGTH, "fillet 的 r", loc)?;
            require_kws(ctx, kw, &["r", "radius"], Exponents::LENGTH, "fillet", loc)?;
            require_kws(ctx, kw, &["seg"], Exponents::ZERO, "fillet", loc)?;
            Ok(None)
        }
        "chamfer" => {
            require_pos(ctx, pos, 1, Exponents::LENGTH, "chamfer 的 c", loc)?;
            require_kws(ctx, kw, &["c", "size"], Exponents::LENGTH, "chamfer", loc)?;
            require_kws(ctx, kw, &["seg"], Exponents::ZERO, "chamfer", loc)?;
            Ok(None)
        }
        "shell" => {
            require_pos(ctx, pos, 1, Exponents::LENGTH, "shell 的 t", loc)?;
            require_kws(
                ctx,
                kw,
                &["t", "thickness"],
                Exponents::LENGTH,
                "shell",
                loc,
            )?;
            require_kws(ctx, kw, &["seg"], Exponents::ZERO, "shell", loc)?;
            Ok(None)
        }
        "offset" => {
            require_pos(ctx, pos, 1, Exponents::LENGTH, "offset 的 d", loc)?;
            require_kws(ctx, kw, &["d", "delta"], Exponents::LENGTH, "offset", loc)?;
            require_kws(ctx, kw, &["seg"], Exponents::ZERO, "offset", loc)?;
            require_kws(ctx, kw, &["miter"], Exponents::ZERO, "offset", loc)?;
            Ok(None)
        }
        "union" | "subtract" | "intersect" | "hull" | "project" => Ok(None),
        "+" | "-" => {
            let result = unify_pos_dims(ctx, pos, &format!("{name} 的操作数"), loc)?;
            Ok(Some(result.unwrap_or(DimExpr::Any)))
        }
        "*" | "/" => {
            let literal_flags: Vec<bool> = (0..pos.len())
                .map(|i| node.arg_literals.get(i).copied().unwrap_or(false))
                .collect();
            let operands: Vec<(Option<DimExpr>, bool)> = pos
                .iter()
                .enumerate()
                .map(|(i, id)| (ctx.dim(*id), literal_flags[i]))
                .collect();
            let result = if name == "*" {
                multiply_chain(ctx.solver, &operands)
            } else {
                divide_chain(ctx.solver, &operands)
            };
            Ok(Some(result))
        }
        "^" | "pow" => {
            if pos.len() >= 2 {
                ctx.require_known(pos[1], Exponents::ZERO, &format!("{name} 的指数"), loc)?;
            }
            if let Some(base) = pos.first().and_then(|id| ctx.dim(*id)) {
                if let Term::Known(exp) = ctx.solver.resolve(base) {
                    if exp.is_zero() {
                        return Ok(Some(DimExpr::Known(Exponents::ZERO)));
                    }
                }
            }
            Ok(Some(DimExpr::Any))
        }
        "%" => {
            let result = unify_pos_dims(ctx, pos, "% 的操作数", loc)?;
            Ok(Some(result.unwrap_or(DimExpr::Any)))
        }
        "min" | "max" => {
            let result = unify_pos_dims(ctx, pos, &format!("{name} 的操作数"), loc)?;
            Ok(Some(result.unwrap_or(DimExpr::Any)))
        }
        "abs" | "floor" | "ceil" | "round" => Ok(Some(
            pos.first()
                .and_then(|id| ctx.dim(*id))
                .unwrap_or(DimExpr::Any),
        )),
        "sign" => Ok(Some(DimExpr::Known(Exponents::ZERO))),
        "sqrt" => {
            let base = pos.first().and_then(|id| ctx.dim(*id));
            if let Some(base) = base {
                if let Term::Known(exp) = ctx.solver.resolve(base) {
                    if exp.is_zero() {
                        return Ok(Some(DimExpr::Known(Exponents::ZERO)));
                    }
                }
            }
            Ok(Some(DimExpr::Any))
        }
        "sin" | "cos" | "tan" => {
            if let Some(id) = pos.first() {
                ctx.require_known(*id, Exponents::ANGLE, &format!("{name} 的角度"), loc)?;
            }
            Ok(Some(DimExpr::Known(Exponents::ZERO)))
        }
        "asin" | "acos" | "atan" => {
            if let Some(id) = pos.first() {
                ctx.require_known(*id, Exponents::ZERO, &format!("{name} 的参数"), loc)?;
            }
            Ok(Some(DimExpr::Known(Exponents::ANGLE)))
        }
        "atan2" => {
            if pos.len() >= 2 {
                if let (Some(a), Some(b)) = (ctx.dim(pos[0]), ctx.dim(pos[1])) {
                    ctx.unify(a, b, "atan2 的两个参数", loc)?;
                }
            }
            Ok(Some(DimExpr::Known(Exponents::ANGLE)))
        }
        "clamp" => {
            let result = unify_pos_dims(ctx, pos, "clamp 的参数", loc)?;
            Ok(Some(result.unwrap_or(DimExpr::Any)))
        }
        "lerp" => {
            if let (Some(a), Some(b)) = (
                pos.first().and_then(|id| ctx.dim(*id)),
                pos.get(1).and_then(|id| ctx.dim(*id)),
            ) {
                ctx.unify(a, b, "lerp 的 a 和 b", loc)?;
            }
            if let Some(id) = pos.get(2) {
                ctx.require_known(*id, Exponents::ZERO, "lerp 的 t", loc)?;
            }
            Ok(Some(
                pos.first()
                    .and_then(|id| ctx.dim(*id))
                    .unwrap_or(DimExpr::Any),
            ))
        }
        "hypot" => {
            let result = unify_pos_dims(ctx, pos, "hypot 的参数", loc)?;
            Ok(Some(result.unwrap_or(DimExpr::Any)))
        }
        "dot" | "cross" => {
            if pos.len() >= 2 {
                if let (Some(a), Some(b)) = (ctx.dim(pos[0]), ctx.dim(pos[1])) {
                    return Ok(Some(product_dimension(ctx.solver, a, b)));
                }
            }
            Ok(Some(DimExpr::Any))
        }
        "==" | "!=" => {
            if let (Some(a), Some(b)) = (
                pos.first().and_then(|id| ctx.dim(*id)),
                pos.get(1).and_then(|id| ctx.dim(*id)),
            ) {
                ctx.unify(a, b, &format!("{name} 的两个操作数"), loc)?;
            }
            Ok(None)
        }
        ">" | ">=" | "<" | "<=" => {
            let _ = unify_pos_dims(ctx, pos, &format!("{name} 的操作数"), loc)?;
            Ok(None)
        }
        _ => {
            if numeric_pos > 0 && matches!(node.ty, Type::Number | Type::Vector) {
                Ok(Some(DimExpr::Any))
            } else {
                Ok(None)
            }
        }
    }
}
