use std::sync::Arc;

use serde_json::{json, Value as JsonValue};

use crate::error::LingError;
use crate::kernel::{Mesh, SectionShape, SolidShape};

/// Geometry held by a scene part: either a CAD solid or an imported mesh asset.
#[derive(Clone)]
pub enum PartGeometry {
    Solid(SolidShape),
    Mesh(Arc<Mesh>),
}

/// One colored part of a render scene.
#[derive(Clone)]
pub struct ColoredPart {
    pub geometry: PartGeometry,
    pub color: String,
    /// Optional per-part render material preset; None inherits the scene material.
    pub material: Option<String>,
    /// Optional display name for the workbench object tree.
    pub name: Option<String>,
}

/// Runtime values of Ling 2.
///
/// `Value` is intentionally free of interpreter-only constructs such as
/// components and environments. That makes it `Send + Sync`, so a compiled
/// feature graph's evaluated nodes can be cached and shared by HTTP/MCP
/// workers. Geometry is reference counted with `Arc`.
#[derive(Clone)]
pub enum Value {
    Number(f64),
    Bool(bool),
    Str(String),
    Vector(Vec<Value>),
    Solid(SolidShape),
    Section(SectionShape),
    /// A solid with an explicit render color, built by `paint`.
    Painted(Arc<ColoredPart>),
    /// A multi-color render scene, built by `scene`.
    Scene(Arc<Vec<ColoredPart>>),
    /// A first-class function/closure value: function ID plus captured values.
    Function {
        function: usize,
        captures: Vec<Value>,
    },
    Null,
}

impl std::fmt::Debug for Value {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.describe())
    }
}

#[derive(Clone, Debug)]
pub struct ParamRecord {
    pub name: String,
    pub value: Value,
    pub description: Option<String>,
    pub tolerance: Option<f64>,
    pub scope: &'static str,
    pub component: Option<String>,
}

impl ParamRecord {
    pub fn to_json(&self) -> JsonValue {
        let mut obj = json!({
            "name": self.name,
            "value": self.value.to_json(),
            "description": self.description,
            "scope": self.scope,
        });
        if let Some(component) = &self.component {
            obj["component"] = json!(component);
        }
        if let Some(tolerance) = self.tolerance {
            obj["tolerance"] = json!(tolerance);
        }
        obj
    }
}

pub fn format_number(n: f64) -> String {
    if !n.is_finite() {
        return n.to_string();
    }
    let rounded = (n * 1e6).round() / 1e6;
    let rounded = if rounded == 0.0 { 0.0 } else { rounded };
    format!("{rounded}")
}

impl Value {
    pub fn to_json(&self) -> JsonValue {
        match self {
            Value::Number(n) => {
                if n.is_finite() {
                    json!(n)
                } else {
                    JsonValue::Null
                }
            }
            Value::Bool(b) => json!(b),
            Value::Str(s) => json!(s),
            Value::Vector(items) => JsonValue::Array(items.iter().map(|v| v.to_json()).collect()),
            Value::Solid(_) => json!("<solid>"),
            Value::Section(_) => json!("<section>"),
            Value::Painted(part) => json!({
                "painted": part.color,
                "material": part.material,
                "name": part.name,
            }),
            Value::Scene(parts) => {
                json!({ "scene": parts.iter().map(|part| json!({
                    "color": part.color,
                    "material": part.material,
                    "name": part.name,
                })).collect::<Vec<_>>() })
            }
            Value::Function { .. } => json!("<function>"),
            Value::Null => JsonValue::Null,
        }
    }

    pub fn from_json(value: &JsonValue) -> Result<Value, LingError> {
        match value {
            JsonValue::Number(n) => n
                .as_f64()
                .map(Value::Number)
                .ok_or_else(|| LingError::new("PARAM_INVALID", "数字参数不是有效数值。")),
            JsonValue::Bool(b) => Ok(Value::Bool(*b)),
            JsonValue::String(s) => Ok(Value::Str(s.clone())),
            JsonValue::Array(items) => {
                let mut out = Vec::with_capacity(items.len());
                for item in items {
                    out.push(Value::from_json(item)?);
                }
                Ok(Value::Vector(out))
            }
            JsonValue::Null => Ok(Value::Null),
            JsonValue::Object(_) => Err(LingError::new(
                "PARAM_INVALID",
                "参数值不能是对象；请使用数字、布尔值、字符串或向量。",
            )),
        }
    }

    /// CLI convenience: strict JSON first, otherwise a plain string.
    pub fn from_cli(text: &str) -> Value {
        if let Ok(json) = serde_json::from_str::<JsonValue>(text) {
            if let Ok(value) = Value::from_json(&json) {
                return value;
            }
        }
        Value::Str(text.to_string())
    }

    pub fn describe(&self) -> String {
        match self {
            Value::Number(n) => format!("数字 {}", format_number(*n)),
            Value::Bool(b) => format!("布尔值 {b}"),
            Value::Str(s) => format!("字符串 {s:?}"),
            Value::Vector(items) => {
                let inner: Vec<String> = items.iter().map(|v| v.describe()).collect();
                format!("向量 [{}]", inner.join(", "))
            }
            Value::Solid(_) => "三维实体".to_string(),
            Value::Section(_) => "二维截面".to_string(),
            Value::Painted(part) => format!("带颜色实体 ({})", part.color),
            Value::Scene(parts) => format!("多材质场景（{} 个分件）", parts.len()),
            Value::Function { function, captures } => {
                if captures.is_empty() {
                    format!("函数 @{function}")
                } else {
                    format!("闭包 @{function} ({} 捕获)", captures.len())
                }
            }
            Value::Null => "空值".to_string(),
        }
    }

    pub fn kind_name(&self) -> &'static str {
        match self {
            Value::Number(_) => "数字",
            Value::Bool(_) => "布尔值",
            Value::Str(_) => "字符串",
            Value::Vector(_) => "向量",
            Value::Solid(_) => "三维实体",
            Value::Section(_) => "二维截面",
            Value::Painted(_) => "带颜色实体",
            Value::Scene(_) => "多材质场景",
            Value::Function { .. } => "函数",
            Value::Null => "空值",
        }
    }

    pub fn as_number(&self) -> Option<f64> {
        match self {
            Value::Number(n) => Some(*n),
            _ => None,
        }
    }

    pub fn is_truthy(&self) -> bool {
        match self {
            Value::Bool(b) => *b,
            Value::Number(n) => *n != 0.0,
            Value::Str(s) => !s.is_empty(),
            Value::Null => false,
            _ => true,
        }
    }

    pub fn is_primitive(&self) -> bool {
        !matches!(
            self,
            Value::Solid(_)
                | Value::Section(_)
                | Value::Painted(_)
                | Value::Scene(_)
                | Value::Function { .. }
        )
    }
}
