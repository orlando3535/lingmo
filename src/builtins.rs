use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use glam::{DMat3, DQuat, DVec3, EulerRot};
use serde_json::{json, Value as JsonValue};

use crate::color::{normalize_color, DEFAULT_COLOR};
use crate::error::LingError;
use crate::gltf::{load_glb, load_glb_nodes};
use crate::kernel::{EdgeSelection, JoinKind, Kernel, Mesh, SectionShape, SolidShape, SweepFrame};
use crate::loader::find_package_root;
use crate::obj::load_obj;
use crate::render::validate_material;
use crate::value::{ColoredPart, PartGeometry, Value};

pub struct Args {
    pub pos: Vec<Value>,
    pub kw: HashMap<String, Value>,
}

pub struct BuiltinDef {
    pub name: &'static str,
    pub group: &'static str,
    pub sig: &'static str,
    pub desc: &'static str,
    pub aliases: &'static [&'static str],
}

pub const BUILTINS: &[BuiltinDef] = &[
    BuiltinDef {
        name: "box",
        group: "shape",
        sig: "(box [x y z] :center false)",
        desc: "长方体。默认范围 0..x, 0..y, 0..z；:center true 时以原点为中心。",
        aliases: &["cube"],
    },
    BuiltinDef {
        name: "square",
        group: "profile",
        sig: "(square [w h] :center false)",
        desc: "二维矩形截面。默认从原点向 +X/+Y 展开；:center true 时居中。",
        aliases: &[],
    },
    BuiltinDef {
        name: "cylinder",
        group: "shape",
        sig: "(cylinder h r :r2 r :seg 64 :center false)",
        desc: "圆柱/圆台，沿 +Z 轴，默认底面在 z=0。:r2 可指定顶部半径；也接受 (cylinder h r r2)。",
        aliases: &[],
    },
    BuiltinDef {
        name: "cone",
        group: "shape",
        sig: "(cone h r1 r2 :seg 64 :center false)",
        desc: "圆台：底半径 r1、顶半径 r2，沿 +Z 轴。",
        aliases: &[],
    },
    BuiltinDef {
        name: "sphere",
        group: "shape",
        sig: "(sphere r :seg 64)",
        desc: "球体，以原点为中心。",
        aliases: &[],
    },
    BuiltinDef {
        name: "torus",
        group: "shape",
        sig: "(torus :r 20 :r2 4 :seg 64)",
        desc: "圆环体，位于 XY 平面；:r 为主半径，:r2 为管半径（必须小于 :r）。",
        aliases: &[],
    },
    BuiltinDef {
        name: "circle",
        group: "profile",
        sig: "(circle r :seg 64)",
        desc: "二维圆形截面，以原点为中心。通常配合 extrude 使用。",
        aliases: &[],
    },
    BuiltinDef {
        name: "poly",
        group: "profile",
        sig: "(poly [[x y] [x y] ...])",
        desc: "二维多边形截面。顶点按顺序给出，程序会自动闭合；多轮廓可组合。",
        aliases: &["polygon"],
    },
    BuiltinDef {
        name: "extrude",
        group: "shape",
        sig: "(extrude profile :h 10 :twist 0 :scale 1 :center false :div 0)",
        desc: "把二维截面沿 +Z 轴挤出。:twist 为顶部扭转角，:scale 为顶部缩放，:div 为中间分层数。",
        aliases: &[],
    },
    BuiltinDef {
        name: "revolve",
        group: "shape",
        sig: "(revolve profile :angle 360 :seg 64)",
        desc: "把二维截面绕 Y 轴旋转，结果以 Z 为高度轴：截面 x 是半径、y 是高度。",
        aliases: &[],
    },
    BuiltinDef {
        name: "loft",
        group: "shape",
        sig: "(loft sec0 sec1 ... :z [z0 z1 ...] :ruled false)",
        desc: "用多个单轮廓截面放样成实体；:z 给出每个截面的高度，至少两个截面。",
        aliases: &[],
    },
    BuiltinDef {
        name: "sweep",
        group: "shape",
        sig: "(sweep profile :path [[x y z] ...] :frame \"fixed\")",
        desc: "沿 3D 折线路径扫掠单轮廓截面；:frame 支持 \"fixed\"、\"torsion\"、\"up\"，up 时用 :up 指定方向。",
        aliases: &[],
    },
    BuiltinDef {
        name: "hole",
        group: "feature",
        sig: "(hole solid :r 3 :depth 10 :at [x y z] :axis [0 0 1] :through false :cbore [r depth] :csink [r depth])",
        desc: "钻孔特征。:at 是开口点，:axis 是指向实体外的表面法线；可指定盲孔深度、通孔、圆柱沉孔 :cbore 或锥形沉孔 :csink。",
        aliases: &[],
    },
    BuiltinDef {
        name: "thread",
        group: "feature",
        sig: "(thread solid :r 3 :pitch 1.5 :depth 10 :at [x y z] :axis [0 0 1] :through false :tooth 0.9)",
        desc: "内螺纹孔特征（简化三角牙型）。先切大径孔，再沿螺旋线并合牙型脊；:tooth 默认 0.6×pitch。",
        aliases: &[],
    },
    BuiltinDef {
        name: "thread-rod",
        group: "feature",
        sig: "(thread-rod :r 5 :length 20 :pitch 1.5 :tooth 0.9 :at [0 0 0] :axis [0 0 1] :seg 64)",
        desc: "外螺纹圆杆特征（简化三角牙型）：先构建小径圆杆，再沿螺旋线并合向外牙型脊；:tooth 默认 0.6×pitch；仅 OCCT 内核支持。",
        aliases: &[],
    },
    BuiltinDef {
        name: "mate",
        group: "feature",
        sig: "(mate solid :from [x y z] :axis [0 0 1] :to [x y z] :to-axis [0 0 1] :roll 0 :flip false)",
        desc: "装配配合：将实体上的点/轴刚体对齐到目标点/轴，返回变换后的实体。:roll 绕目标轴旋转，:flip 反向目标轴（用于面法线相对）。",
        aliases: &[],
    },
    BuiltinDef {
        name: "paint",
        group: "scene",
        sig: "(paint \"#RRGGBB\" solid [:material product|matte|metal|chrome|rubber|glossy])",
        desc: "给实体设置渲染颜色和可选的分件材质，供 scene 多材质分件使用；不改变几何，metrics/STEP 对 scene 使用分件并集。",
        aliases: &[],
    },
    BuiltinDef {
        name: "scene",
        group: "scene",
        sig: "(scene (paint color solid) ...)",
        desc: "把多个带颜色的实体组合成多材质渲染场景；渲染使用各分件颜色，metrics/STEP/体积使用并集。",
        aliases: &[],
    },
    BuiltinDef {
        name: "variant",
        group: "data",
        sig: "(variant \"tag\" field ...)",
        desc: "构造带标签的 ADT 值；通常使用 datatype 声明的构造器调用。",
        aliases: &[],
    },
    BuiltinDef {
        name: "variant-tag",
        group: "data",
        sig: "(variant-tag value)",
        desc: "读取 ADT 变体的标签字符串。",
        aliases: &[],
    },
    BuiltinDef {
        name: "variant-field",
        group: "data",
        sig: "(variant-field value index)",
        desc: "读取 ADT 变体的第 index 个字段（从 0 开始）。",
        aliases: &[],
    },
    BuiltinDef {
        name: "edge-ids",
        group: "shape",
        sig: "(edge-ids solid)",
        desc: "返回当前构建中 OCCT B-rep 的边 TShape ID 向量，供 fillet/chamfer 的 :edge-id 选择。",
        aliases: &[],
    },
    BuiltinDef {
        name: "face-ids",
        group: "shape",
        sig: "(face-ids solid)",
        desc: "返回当前构建中 OCCT B-rep 的面 TShape ID 向量，供 fillet/chamfer 的 :face-id 选择。",
        aliases: &[],
    },
    BuiltinDef {
        name: "union",
        group: "boolean",
        sig: "(union a b ...)",
        desc: "并集，从左到右。支持实体和同类型二维截面。",
        aliases: &[],
    },
    BuiltinDef {
        name: "subtract",
        group: "boolean",
        sig: "(subtract a b ...)",
        desc: "差集，从左到右。支持实体和同类型二维截面。",
        aliases: &["difference", "cut"],
    },
    BuiltinDef {
        name: "intersect",
        group: "boolean",
        sig: "(intersect a b ...)",
        desc: "交集，从左到右。支持实体和同类型二维截面。",
        aliases: &["intersection"],
    },
    BuiltinDef {
        name: "move",
        group: "transform",
        sig: "(move [dx dy dz] geometry)",
        desc: "平移几何体。参数顺序可交换；截面的向量为二维。",
        aliases: &[],
    },
    BuiltinDef {
        name: "rotate",
        group: "transform",
        sig: "(rotate [rx ry rz] geometry)",
        desc: "旋转（角度制）。实体按 X/Y/Z 欧拉角；截面只需一个角度（绕 Z 轴）。",
        aliases: &[],
    },
    BuiltinDef {
        name: "scale",
        group: "transform",
        sig: "(scale s geometry)",
        desc: "缩放。s 为正数或对应维度的向量。",
        aliases: &[],
    },
    BuiltinDef {
        name: "mirror",
        group: "transform",
        sig: "(mirror [nx ny nz] geometry)",
        desc: "关于过原点的平面镜像，向量是平面法线。",
        aliases: &[],
    },
    BuiltinDef {
        name: "pattern",
        group: "transform",
        sig: "(pattern geometry :count 3 :step [20 0 0])",
        desc: "线性阵列：复制 count 份，相邻副本平移 step，再求并集。",
        aliases: &[],
    },
    BuiltinDef {
        name: "ring",
        group: "transform",
        sig: "(ring geometry :count 6 :radius 20 :angle 360)",
        desc: "圆周阵列：在 XY 平面内绕原点均匀分布 count 份。",
        aliases: &[],
    },
    BuiltinDef {
        name: "hull",
        group: "boolean",
        sig: "(hull a b ...)",
        desc: "凸包：对多个实体或二维截面做凸包。",
        aliases: &[],
    },
    BuiltinDef {
        name: "slice",
        group: "boolean",
        sig: "(slice solid :z 0)",
        desc: "在高度 z 处水平切一刀，返回二维截面。",
        aliases: &[],
    },
    BuiltinDef {
        name: "project",
        group: "boolean",
        sig: "(project solid)",
        desc: "返回实体向 XY 平面的投影轮廓（二维截面）。",
        aliases: &[],
    },
    BuiltinDef {
        name: "fillet",
        group: "refine",
        sig: "(fillet geometry :r 2 :seg 24 [:edge-axis [0 0 1] | :face-normal [0 0 1] | :edge-name \"top\" | :face-name \"top\" | :edge-point [x y z] | :face-point [x y z]])",
        desc: "倒圆：OCCT 内核为精确 B-rep 全边倒圆；可用 :edge-axis 选平行边、:face-normal 选面、:edge-name/:face-name 按语义名称选择、:edge-point/:face-point 选最近边/面。默认内核为形态学凸边倒圆。",
        aliases: &[],
    },
    BuiltinDef {
        name: "chamfer",
        group: "refine",
        sig: "(chamfer geometry :c 1 [:edge-axis [0 0 1] | :face-normal [0 0 1] | :edge-name \"top\" | :face-name \"top\" | :edge-point [x y z] | :face-point [x y z]])",
        desc: "倒角：OCCT 内核为精确 B-rep 全边倒角，可用 :edge-axis、:face-normal、:edge-name/:face-name、:edge-point 或 :face-point 选择边/面；默认内核为形态学凸边倒角。",
        aliases: &[],
    },
    BuiltinDef {
        name: "shell",
        group: "refine",
        sig: "(shell solid :t 2 :seg 24)",
        desc: "抽壳：得到有壁厚 t 的封闭空心实体（内部空腔，不开口）。",
        aliases: &[],
    },
    BuiltinDef {
        name: "offset",
        group: "refine",
        sig: "(offset section :d 2 :join \"round\" :seg 32)",
        desc: "二维截面偏移：d > 0 外扩，d < 0 内缩。:join 可选 round/miter/bevel/square。",
        aliases: &[],
    },
    BuiltinDef {
        name: "+",
        group: "math",
        sig: "(+ a b ...)",
        desc: "数字求和，或同维向量逐项相加。",
        aliases: &[],
    },
    BuiltinDef {
        name: "-",
        group: "math",
        sig: "(- a ...)",
        desc: "数字/向量减法；单参数时为取负。",
        aliases: &[],
    },
    BuiltinDef {
        name: "*",
        group: "math",
        sig: "(* a b ...)",
        desc: "乘法；支持标量 × 向量。",
        aliases: &[],
    },
    BuiltinDef {
        name: "/",
        group: "math",
        sig: "(/ a b ...)",
        desc: "除法；向量可除以标量。",
        aliases: &[],
    },
    BuiltinDef {
        name: "^",
        group: "math",
        sig: "(^ a b)",
        desc: "幂运算 a^b。",
        aliases: &[],
    },
    BuiltinDef {
        name: "pow",
        group: "math",
        sig: "(pow a b)",
        desc: "幂运算 a^b。",
        aliases: &[],
    },
    BuiltinDef {
        name: "%",
        group: "math",
        sig: "(% a b)",
        desc: "取模（余数）。",
        aliases: &[],
    },
    BuiltinDef {
        name: "min",
        group: "math",
        sig: "(min a b ...)",
        desc: "取最小值。",
        aliases: &[],
    },
    BuiltinDef {
        name: "max",
        group: "math",
        sig: "(max a b ...)",
        desc: "取最大值。",
        aliases: &[],
    },
    BuiltinDef {
        name: "abs",
        group: "math",
        sig: "(abs x)",
        desc: "绝对值。",
        aliases: &[],
    },
    BuiltinDef {
        name: "sqrt",
        group: "math",
        sig: "(sqrt x)",
        desc: "平方根（x 必须 >= 0）。",
        aliases: &[],
    },
    BuiltinDef {
        name: "floor",
        group: "math",
        sig: "(floor x)",
        desc: "向下取整。",
        aliases: &[],
    },
    BuiltinDef {
        name: "ceil",
        group: "math",
        sig: "(ceil x)",
        desc: "向上取整。",
        aliases: &[],
    },
    BuiltinDef {
        name: "round",
        group: "math",
        sig: "(round x)",
        desc: "四舍五入到整数。",
        aliases: &[],
    },
    BuiltinDef {
        name: "sign",
        group: "math",
        sig: "(sign x)",
        desc: "符号：-1、0 或 1。",
        aliases: &[],
    },
    BuiltinDef {
        name: "sin",
        group: "math",
        sig: "(sin deg)",
        desc: "正弦，角度制。",
        aliases: &[],
    },
    BuiltinDef {
        name: "cos",
        group: "math",
        sig: "(cos deg)",
        desc: "余弦，角度制。",
        aliases: &[],
    },
    BuiltinDef {
        name: "tan",
        group: "math",
        sig: "(tan deg)",
        desc: "正切，角度制。",
        aliases: &[],
    },
    BuiltinDef {
        name: "asin",
        group: "math",
        sig: "(asin x)",
        desc: "反正弦，返回角度制，x ∈ [-1,1]。",
        aliases: &[],
    },
    BuiltinDef {
        name: "acos",
        group: "math",
        sig: "(acos x)",
        desc: "反余弦，返回角度制，x ∈ [-1,1]。",
        aliases: &[],
    },
    BuiltinDef {
        name: "atan",
        group: "math",
        sig: "(atan x)",
        desc: "反正切，返回角度制。",
        aliases: &[],
    },
    BuiltinDef {
        name: "atan2",
        group: "math",
        sig: "(atan2 y x)",
        desc: "两参数反正切，返回角度制。",
        aliases: &[],
    },
    BuiltinDef {
        name: "clamp",
        group: "math",
        sig: "(clamp x lo hi)",
        desc: "把 x 限制在 [lo, hi]。",
        aliases: &[],
    },
    BuiltinDef {
        name: "lerp",
        group: "math",
        sig: "(lerp a b t)",
        desc: "线性插值 a + (b-a)*t。",
        aliases: &[],
    },
    BuiltinDef {
        name: "hypot",
        group: "math",
        sig: "(hypot a b ...)",
        desc: "欧几里得范数 sqrt(a²+b²+...)。",
        aliases: &[],
    },
    BuiltinDef {
        name: "dot",
        group: "math",
        sig: "(dot a b)",
        desc: "两个同维向量的点积。",
        aliases: &[],
    },
    BuiltinDef {
        name: "cross",
        group: "math",
        sig: "(cross a b)",
        desc: "两个三维向量的叉积。",
        aliases: &[],
    },
    BuiltinDef {
        name: "==",
        group: "math",
        sig: "(== a b)",
        desc: "相等比较。",
        aliases: &[],
    },
    BuiltinDef {
        name: "!=",
        group: "math",
        sig: "(!= a b)",
        desc: "不相等比较。",
        aliases: &[],
    },
    BuiltinDef {
        name: ">",
        group: "math",
        sig: "(> a b ...)",
        desc: "大于比较。",
        aliases: &[],
    },
    BuiltinDef {
        name: ">=",
        group: "math",
        sig: "(>= a b ...)",
        desc: "大于等于比较。",
        aliases: &[],
    },
    BuiltinDef {
        name: "<",
        group: "math",
        sig: "(< a b ...)",
        desc: "小于比较。",
        aliases: &[],
    },
    BuiltinDef {
        name: "<=",
        group: "math",
        sig: "(<= a b ...)",
        desc: "小于等于比较。",
        aliases: &[],
    },
    BuiltinDef {
        name: "import-obj",
        group: "io",
        sig: "(import-obj \"model.obj\" :name \"hero\" :color \"#60a5fa\" :material \"glossy\" :translate [0 0 0] :rotate [0 0 0] :scale 1)",
        desc: "导入 Wavefront OBJ 网格作为 CG 场景分件；支持颜色/材质/名称和 translate/rotate/scale；OBJ 材质、UV 和对象名暂不解析。",
        aliases: &[],
    },
    BuiltinDef {
        name: "import-glb",
        group: "io",
        sig: "(import-glb \"model.glb\" :name \"hero\" :color \"#60a5fa\" :material \"glossy\" :translate [0 0 0] :rotate [0 0 0] :scale 1 :split true)",
        desc: "导入 glTF 2.0 二进制 GLB 的三角形几何；支持节点层级/TRS/matrix；:split true 时按节点返回命名场景分件；忽略材质、纹理、UV、骨骼、动画和 Draco/meshopt 压缩。",
        aliases: &[],
    },
    BuiltinDef {
        name: "import-step",
        group: "io",
        sig: "(import-step \"part.step\")",
        desc: "导入 STEP/B-rep 文件并返回实体（多实体自动取并集）；需要 OCCT 内核。",
        aliases: &["step"],
    },
];

pub fn resolve(name: &str) -> Option<&'static BuiltinDef> {
    BUILTINS
        .iter()
        .find(|def| def.name == name || def.aliases.contains(&name))
}

pub fn names() -> Vec<String> {
    let mut out = Vec::new();
    for def in BUILTINS {
        out.push(def.name.to_string());
        for alias in def.aliases {
            out.push((*alias).to_string());
        }
    }
    out
}

pub fn capabilities() -> JsonValue {
    let mut groups: Vec<(&str, Vec<JsonValue>)> = Vec::new();
    for def in BUILTINS {
        let item = if def.aliases.is_empty() {
            json!({ "name": def.name, "signature": def.sig, "description": def.desc })
        } else {
            json!({ "name": def.name, "signature": def.sig, "description": def.desc, "aliases": def.aliases })
        };
        match groups.iter_mut().find(|(g, _)| *g == def.group) {
            Some((_, items)) => items.push(item),
            None => groups.push((def.group, vec![item])),
        }
    }
    json!({
        "language": "Ling",
        "version": env!("CARGO_PKG_VERSION"),
        "kernel": crate::model::kernel_version_string(),
        "conventions": {
            "units": "长度默认 mm，角度默认度；支持 10mm/2cm/1in 后缀",
            "axes": "Z 向上；box/cylinder 默认贴地（z=0，XY 从 0 开始或圆心在原点）",
            "color": "颜色为模型级属性，使用 #RRGGBB 或常用英文名"
        },
        "groups": groups.into_iter().map(|(group, items)| json!({ "group": group, "items": items })).collect::<Vec<_>>()
    })
}

fn fail(code: &str, message: impl Into<String>, hint: impl Into<String>) -> LingError {
    LingError::new(code, message).with_hint(hint)
}

fn type_error(what: &str, got: &Value, expected: &str) -> LingError {
    LingError::new(
        "TYPE_ERROR",
        format!(
            "{what} 的类型不对：需要{expected}，但得到{}。",
            got.describe()
        ),
    )
    .with_hint("请检查这个参数的类型。")
}

fn unknown_kw(args: &Args, allowed: &[&str], op: &str) -> Result<(), LingError> {
    for key in args.kw.keys() {
        if !allowed.contains(&key.as_str()) {
            let hint = if allowed.is_empty() {
                format!("{op} 不接受关键字参数。")
            } else {
                format!(
                    "可用关键字：{}。",
                    allowed
                        .iter()
                        .map(|k| format!(":{k}"))
                        .collect::<Vec<_>>()
                        .join(" ")
                )
            };
            return Err(fail(
                "UNKNOWN_KEYWORD",
                format!("{op} 不认识关键字 :{key}。"),
                hint,
            ));
        }
    }
    Ok(())
}

fn pick<'a>(args: &'a Args, aliases: &[&str]) -> Result<Option<&'a Value>, LingError> {
    let mut hit: Option<&str> = None;
    for alias in aliases {
        if args.kw.contains_key(*alias) {
            if let Some(prev) = hit {
                return Err(fail(
                    "DUPLICATE_ARG",
                    format!("参数重复：:{prev} 与 :{alias} 含义相同。"),
                    "只保留一个。",
                ));
            }
            hit = Some(alias);
        }
    }
    Ok(hit.and_then(|name| args.kw.get(name)))
}

fn no_kw(args: &Args, op: &str) -> Result<(), LingError> {
    unknown_kw(args, &[], op)
}

fn as_number(value: &Value, what: &str) -> Result<f64, LingError> {
    match value {
        Value::Number(n) if n.is_finite() => Ok(*n),
        _ => Err(type_error(what, value, "有限数字")),
    }
}

fn as_bool(value: &Value, what: &str) -> Result<bool, LingError> {
    match value {
        Value::Bool(b) => Ok(*b),
        _ => Err(type_error(what, value, "布尔值 true/false")),
    }
}

fn as_string<'a>(value: &'a Value, what: &str) -> Result<&'a str, LingError> {
    match value {
        Value::Str(s) => Ok(s),
        _ => Err(type_error(what, value, "字符串")),
    }
}

fn as_f64_vec(value: &Value, dims: Option<usize>, what: &str) -> Result<Vec<f64>, LingError> {
    let items = match value {
        Value::Vector(items) => items,
        _ => return Err(type_error(what, value, "数字向量")),
    };
    if let Some(d) = dims {
        if items.len() != d {
            return Err(fail(
                "TYPE_ERROR",
                format!(
                    "{what} 需要长度为 {d} 的向量，但得到 {} 个元素。",
                    items.len()
                ),
                "请检查向量的维度。",
            ));
        }
    }
    let mut out = Vec::with_capacity(items.len());
    for (i, item) in items.iter().enumerate() {
        out.push(as_number(item, &format!("{what}[{i}]"))?);
    }
    Ok(out)
}

fn as_bool_kw(args: &Args, names: &[&str], default: bool, what: &str) -> Result<bool, LingError> {
    match pick(args, names)? {
        Some(v) => as_bool(v, what),
        None => Ok(default),
    }
}

fn as_int(value: &Value, what: &str, min: i64, max: i64) -> Result<i64, LingError> {
    let n = as_number(value, what)?;
    if n.fract() != 0.0 {
        return Err(fail(
            "VALUE_RANGE",
            format!("{what} 必须是整数，得到 {n}。"),
            "请改成整数。",
        ));
    }
    let n = n as i64;
    if n < min || n > max {
        return Err(fail(
            "VALUE_RANGE",
            format!("{what} 必须在 {min} 到 {max} 之间，得到 {n}。"),
            "请调整这个参数。",
        ));
    }
    Ok(n)
}

fn positive(value: &Value, what: &str) -> Result<f64, LingError> {
    let n = as_number(value, what)?;
    if n <= 0.0 {
        return Err(fail(
            "VALUE_RANGE",
            format!("{what} 必须大于 0，得到 {n}。"),
            "请使用正数。",
        ));
    }
    Ok(n)
}

fn nonneg(value: &Value, what: &str) -> Result<f64, LingError> {
    let n = as_number(value, what)?;
    if n < 0.0 {
        return Err(fail(
            "VALUE_RANGE",
            format!("{what} 不能小于 0，得到 {n}。"),
            "请调整这个参数。",
        ));
    }
    Ok(n)
}

fn seg_arg(args: &Args, default: usize, min: usize, max: usize) -> Result<i32, LingError> {
    match pick(args, &["seg"])? {
        Some(v) => Ok(as_int(v, "seg", min as i64, max as i64)? as i32),
        None => Ok(default as i32),
    }
}

fn size_arg(args: &Args, dims: usize, op: &str) -> Result<Vec<f64>, LingError> {
    if let Some(size) = pick(args, &["size"])? {
        if !args.pos.is_empty() {
            return Err(fail(
                "DUPLICATE_ARG",
                format!("{op} 同时给出了位置尺寸和 :size。"),
                "只保留一种写法。",
            ));
        }
        return as_f64_vec(size, Some(dims), &format!("{op} 的 size"));
    }
    if args.pos.len() == 1 {
        return as_f64_vec(&args.pos[0], Some(dims), &format!("{op} 的 size"));
    }
    if args.pos.len() == dims {
        let mut out = Vec::with_capacity(dims);
        for (i, v) in args.pos.iter().enumerate() {
            out.push(as_number(v, &format!("{op} 的 size[{i}]"))?);
        }
        return Ok(out);
    }
    Err(fail(
        "ARG_COUNT",
        format!("{op} 需要 {dims} 个尺寸。"),
        format!("例如：({op} [{}])。", vec!["x"; dims].join(" ")),
    ))
}

fn geo_kind(value: &Value) -> Option<&'static str> {
    match value {
        Value::Solid(_) => Some("solid"),
        Value::Section(_) => Some("section"),
        _ => None,
    }
}

fn resolve_asset_path(raw: &str) -> PathBuf {
    let path = Path::new(raw);
    if path.is_absolute() || path.exists() {
        path.to_path_buf()
    } else {
        find_package_root().join(path)
    }
}

pub(crate) fn transform_mesh(
    mut mesh: Mesh,
    translate: [f64; 3],
    rotate: [f64; 3],
    scale: [f64; 3],
) -> Mesh {
    let rotation = DQuat::from_euler(
        EulerRot::XYZ,
        rotate[0].to_radians(),
        rotate[1].to_radians(),
        rotate[2].to_radians(),
    );
    let offset = DVec3::from_array(translate);
    for chunk in mesh.positions.chunks_exact_mut(3) {
        let point = DVec3::new(
            chunk[0] * scale[0],
            chunk[1] * scale[1],
            chunk[2] * scale[2],
        );
        let point = rotation * point + offset;
        chunk[0] = point.x;
        chunk[1] = point.y;
        chunk[2] = point.z;
    }
    if let Some(normals) = mesh.normals.as_mut() {
        let inverse = DVec3::new(1.0 / scale[0], 1.0 / scale[1], 1.0 / scale[2]);
        for chunk in normals.chunks_exact_mut(3) {
            let normal = DVec3::new(
                chunk[0] * inverse.x,
                chunk[1] * inverse.y,
                chunk[2] * inverse.z,
            );
            let normal = (rotation * normal).try_normalize().unwrap_or(DVec3::ZERO);
            chunk[0] = normal.x;
            chunk[1] = normal.y;
            chunk[2] = normal.z;
        }
    }
    mesh
}

fn mesh_part_from_args(args: &Args, path: &Path, mesh: Mesh, op: &str) -> Result<Value, LingError> {
    mesh_part_from_args_named(args, path, mesh, op, None)
}

fn mesh_part_from_args_named(
    args: &Args,
    path: &Path,
    mesh: Mesh,
    op: &str,
    name_override: Option<String>,
) -> Result<Value, LingError> {
    let translate = match pick(args, &["translate"])? {
        Some(value) => {
            let vector = num_vector_arg(value, 3, &format!("{op} 的 translate"))?;
            [vector[0], vector[1], vector[2]]
        }
        None => [0.0, 0.0, 0.0],
    };
    let rotate = match pick(args, &["rotate"])? {
        Some(value) => {
            let vector = num_vector_arg(value, 3, &format!("{op} 的 rotate"))?;
            [vector[0], vector[1], vector[2]]
        }
        None => [0.0, 0.0, 0.0],
    };
    let scale = match pick(args, &["scale"])? {
        Some(value) => {
            let vector = num_vec_or_number(value, 3, &format!("{op} 的 scale"))?;
            [vector[0], vector[1], vector[2]]
        }
        None => [1.0, 1.0, 1.0],
    };
    if scale
        .iter()
        .any(|value| !value.is_finite() || *value <= 0.0)
    {
        return Err(fail(
            "VALUE_RANGE",
            format!("{op} 的 :scale 必须是正数（或 3 个正数）。"),
            "例如 :scale 1 或 :scale [1 1 1]。",
        ));
    }
    let mut mesh = transform_mesh(mesh, translate, rotate, scale);
    let color_pick = pick(args, &["color"])?;
    let color = match color_pick {
        Some(value) => {
            let raw = as_string(value, &format!("{op} 的 color"))?;
            mesh.colors = None;
            normalize_color(raw).ok_or_else(|| {
                fail(
                    "INVALID_COLOR",
                    format!("无法识别 {op} 颜色 '{raw}'。"),
                    "使用 #RGB/#RRGGBB 或常用颜色名。",
                )
            })?
        }
        None => mesh
            .colors
            .as_ref()
            .and_then(|colors| colors.first())
            .map(|color| format!("#{:02x}{:02x}{:02x}", color[0], color[1], color[2]))
            .unwrap_or_else(|| DEFAULT_COLOR.to_string()),
    };
    let material = match pick(args, &["material"])? {
        Some(value) => {
            let name = as_string(value, &format!("{op} 的 material"))?.to_string();
            validate_material(&name).map_err(|message| fail("VALUE_RANGE", message, ""))?;
            Some(name)
        }
        None => None,
    };
    let name = match name_override {
        Some(name) => Some(name),
        None => match pick(args, &["name"])? {
            Some(value) => Some(as_string(value, &format!("{op} 的 name"))?.to_string()),
            None => path
                .file_stem()
                .and_then(|stem| stem.to_str())
                .map(|stem| stem.to_string()),
        },
    };
    Ok(Value::Painted(Arc::new(ColoredPart {
        geometry: PartGeometry::Mesh(Arc::new(mesh)),
        color,
        material,
        name,
    })))
}

fn as_solid<'a>(value: &'a Value, what: &str) -> Result<&'a SolidShape, LingError> {
    match value {
        Value::Solid(m) => Ok(m),
        _ => Err(type_error(what, value, "三维实体")),
    }
}

fn as_section<'a>(value: &'a Value, what: &str) -> Result<&'a SectionShape, LingError> {
    match value {
        Value::Section(s) => Ok(s),
        _ => Err(type_error(what, value, "二维截面")),
    }
}

fn variant_items<'a>(value: &'a Value, what: &str) -> Result<&'a [Value], LingError> {
    match value {
        Value::Vector(items) if matches!(items.first(), Some(Value::Str(_))) => Ok(items),
        _ => Err(fail(
            "TYPE_ERROR",
            format!("{what} 必须是 datatype 构造器生成的变体值。"),
            "例如先用 (datatype Option (Some x) (None)) 声明，再使用 (Some 1)。",
        )),
    }
}

fn geometry_list(args: &Args, op: &str, min: usize) -> Result<Vec<Value>, LingError> {
    if args.pos.len() < min {
        return Err(fail(
            "ARG_COUNT",
            format!("{op} 至少需要 {min} 个几何体参数。"),
            "请补充几何体参数。",
        ));
    }
    no_kw(args, op)?;
    let kind = geo_kind(&args.pos[0])
        .ok_or_else(|| type_error(&format!("{op} 的参数"), &args.pos[0], "几何体"))?;
    for (i, value) in args.pos.iter().enumerate() {
        match geo_kind(value) {
            Some(k) if k == kind => {}
            Some(_) => {
                return Err(fail(
                    "TYPE_ERROR",
                    format!("{op} 不能混用实体和截面。"),
                    "对二维截面使用二维布尔运算，对三维实体使用三维布尔运算，类型必须一致。",
                ))
            }
            None => {
                return Err(type_error(
                    &format!("{op} 的参数 #{}", i + 1),
                    value,
                    "几何体（实体或截面）",
                ))
            }
        }
    }
    Ok(args.pos.clone())
}

fn transform_split<'a>(args: &'a Args, op: &str) -> Result<(&'a Value, &'a Value), LingError> {
    no_kw(args, op)?;
    if args.pos.len() != 2 {
        return Err(fail(
            "ARG_COUNT",
            format!("{op} 需要 2 个参数：几何体和一个向量/数字。"),
            "参数顺序可以交换。",
        ));
    }
    if geo_kind(&args.pos[0]).is_some() {
        Ok((&args.pos[0], &args.pos[1]))
    } else if geo_kind(&args.pos[1]).is_some() {
        Ok((&args.pos[1], &args.pos[0]))
    } else {
        Err(type_error(&format!("{op} 的参数"), &args.pos[0], "几何体"))
    }
}

fn num_vec_or_number(value: &Value, dims: usize, what: &str) -> Result<Vec<f64>, LingError> {
    match value {
        Value::Number(n) => {
            if *n <= 0.0 {
                return Err(fail(
                    "VALUE_RANGE",
                    format!("{what} 必须大于 0，得到 {n}。"),
                    "请使用正数。",
                ));
            }
            Ok(vec![*n; dims])
        }
        Value::Vector(_) => {
            let v = as_f64_vec(value, Some(dims), what)?;
            if v.iter().any(|x| *x <= 0.0) {
                return Err(fail(
                    "VALUE_RANGE",
                    format!("{what} 的每个分量都必须大于 0。"),
                    "请调整缩放比例。",
                ));
            }
            Ok(v)
        }
        _ => Err(type_error(what, value, "正数或向量")),
    }
}

fn expected_dim_hint(dims: usize) -> String {
    format!(
        "例如 [{}]。",
        (0..dims)
            .map(|i| match i {
                0 => "x",
                1 => "y",
                _ => "z",
            })
            .collect::<Vec<_>>()
            .join(" ")
    )
}

fn num_vector_arg(value: &Value, dims: usize, what: &str) -> Result<Vec<f64>, LingError> {
    as_f64_vec(value, Some(dims), what).map_err(|e| {
        let old = e.hint.clone().unwrap_or_default();
        e.with_hint(format!("{} {}", old, expected_dim_hint(dims)))
    })
}

fn vec3_value(value: &Value, what: &str) -> Result<[f64; 3], LingError> {
    let v = num_vector_arg(value, 3, what)?;
    Ok([v[0], v[1], v[2]])
}

fn unit_axis(value: &Value, what: &str) -> Result<DVec3, LingError> {
    let v = vec3_value(value, what)?;
    let v = DVec3::from_array(v);
    let len = v.length();
    if !len.is_finite() || len <= 1e-12 {
        return Err(fail(
            "VALUE_RANGE",
            format!("{what} 不能是零向量。"),
            "轴向量必须有一个非零方向。",
        ));
    }
    Ok(v / len)
}

/// Solve a rigid point/axis mate: rotate the source axis onto the target axis
/// (with optional roll and flip), then translate the source point to the target.
/// Returns the XYZ Euler angles accepted by `Kernel::rotate_solid` and the
/// world-space translation to apply after the rotation.
fn mate_motion(
    from: [f64; 3],
    axis: DVec3,
    to: [f64; 3],
    to_axis: DVec3,
    roll: f64,
    flip: bool,
) -> ([f64; 3], [f64; 3]) {
    let from = DVec3::from_array(from);
    let to = DVec3::from_array(to);
    let target = if flip { -to_axis } else { to_axis };
    let mut rotation = DQuat::from_rotation_arc(axis, target);
    if roll != 0.0 {
        rotation = DQuat::from_axis_angle(target, roll.to_radians()) * rotation;
    }
    let matrix = DMat3::from_quat(rotation);
    let cos_y = (matrix.x_axis.x * matrix.x_axis.x + matrix.x_axis.y * matrix.x_axis.y).sqrt();
    let (rx, ry, rz) = if cos_y > 1e-9 {
        (
            matrix.y_axis.z.atan2(matrix.z_axis.z),
            (-matrix.x_axis.z).atan2(cos_y),
            matrix.x_axis.y.atan2(matrix.x_axis.x),
        )
    } else {
        // Gimbal lock: choose X=0 and recover Z from the rotated Y basis.
        (
            0.0,
            (-matrix.x_axis.z).atan2(0.0),
            (-matrix.y_axis.x).atan2(matrix.y_axis.y),
        )
    };
    let rotated_from = rotation * from;
    let translation = to - rotated_from;
    (
        [rx.to_degrees(), ry.to_degrees(), rz.to_degrees()],
        translation.to_array(),
    )
}

fn points_arg(value: &Value, what: &str) -> Result<Vec<[f64; 2]>, LingError> {
    let items = match value {
        Value::Vector(items) => items,
        _ => return Err(type_error(what, value, "由 [x y] 组成的轮廓")),
    };
    if items.len() < 3 {
        return Err(fail(
            "VALUE_RANGE",
            format!("{what} 至少需要 3 个顶点。"),
            "多边形轮廓需要至少 3 个点。",
        ));
    }
    items
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let v = as_f64_vec(p, Some(2), &format!("{what} 顶点 #{i}"))?;
            Ok([v[0], v[1]])
        })
        .collect()
}

fn path_points_arg(value: &Value, what: &str) -> Result<Vec<[f64; 3]>, LingError> {
    let items = match value {
        Value::Vector(items) => items,
        _ => return Err(type_error(what, value, "由 [x y z] 组成的路径")),
    };
    if items.len() < 2 {
        return Err(fail(
            "VALUE_RANGE",
            format!("{what} 至少需要 2 个点。"),
            "路径由至少两个三维点组成。",
        ));
    }
    items
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let v = as_f64_vec(p, Some(3), &format!("{what} 点 #{i}"))?;
            Ok([v[0], v[1], v[2]])
        })
        .collect()
}

fn z_axis_euler(target: [f64; 3], what: &str) -> Result<[f64; 3], LingError> {
    let length = (target[0] * target[0] + target[1] * target[1] + target[2] * target[2]).sqrt();
    if !length.is_finite() || length <= 1e-12 {
        return Err(fail(
            "VALUE_RANGE",
            format!("{what} 不能是零向量。"),
            "请给出非零方向。",
        ));
    }
    let x = target[0] / length;
    let y = target[1] / length;
    let z = (target[2] / length).clamp(-1.0, 1.0);
    let beta = z.acos().to_degrees();
    let gamma = if x.abs() + y.abs() > 1e-12 {
        y.atan2(x).to_degrees()
    } else {
        0.0
    };
    Ok([0.0, beta, gamma])
}

fn through_axis_length(
    kernel: &dyn Kernel,
    solid: &SolidShape,
    at: [f64; 3],
    inward: [f64; 3],
) -> Result<f64, LingError> {
    let Some((min, max)) = kernel.solid_bounding_box(solid) else {
        return Err(fail(
            "GEOMETRY_ERROR",
            "无法计算贯穿长度：实体边界为空。",
            "",
        ));
    };
    let mut longest: f64 = 0.0;
    for x in [min[0], max[0]] {
        for y in [min[1], max[1]] {
            for z in [min[2], max[2]] {
                let distance =
                    (x - at[0]) * inward[0] + (y - at[1]) * inward[1] + (z - at[2]) * inward[2];
                if distance > longest {
                    longest = distance;
                }
            }
        }
    }
    Ok(longest)
}

fn integer_list_arg(value: &Value, what: &str) -> Result<Vec<u64>, LingError> {
    let items: Vec<&Value> = match value {
        Value::Number(_) => vec![value],
        Value::Vector(items) => items.iter().collect(),
        _ => return Err(type_error(what, value, "整数或整数向量")),
    };
    items
        .iter()
        .map(|item| Ok(as_int(item, what, 0, i64::MAX)? as u64))
        .collect()
}

fn looks_like_point(value: &Value) -> bool {
    matches!(value, Value::Vector(items) if items.len() == 2 && items.iter().all(|v| matches!(v, Value::Number(_))))
}

fn looks_like_contour(value: &Value) -> bool {
    matches!(value, Value::Vector(items) if !items.is_empty() && items.iter().all(looks_like_point))
}

fn named_normal(name: &str) -> Option<[f64; 3]> {
    match name.trim().to_ascii_lowercase().as_str() {
        "top" | "up" | "z+" | "上面" | "顶面" | "顶部" => Some([0.0, 0.0, 1.0]),
        "bottom" | "down" | "z-" | "下面" | "底面" | "底部" => Some([0.0, 0.0, -1.0]),
        "front" | "y-" | "前面" => Some([0.0, -1.0, 0.0]),
        "back" | "y+" | "后面" => Some([0.0, 1.0, 0.0]),
        "right" | "x+" | "右面" => Some([1.0, 0.0, 0.0]),
        "left" | "x-" | "左面" => Some([-1.0, 0.0, 0.0]),
        _ => None,
    }
}

fn named_edge_axis(name: &str) -> Option<[f64; 3]> {
    match name.trim().to_ascii_lowercase().as_str() {
        "x" | "x-axis" | "axis-x" => Some([1.0, 0.0, 0.0]),
        "y" | "y-axis" | "axis-y" => Some([0.0, 1.0, 0.0]),
        "z" | "z-axis" | "axis-z" | "vertical" => Some([0.0, 0.0, 1.0]),
        _ => None,
    }
}

fn selection_arg(args: &Args, op: &str) -> Result<EdgeSelection, LingError> {
    let mut selections = Vec::new();
    if let Some(value) = pick(args, &["edge-axis"])? {
        let v = as_f64_vec(value, Some(3), &format!("{op} 的 edge-axis"))?;
        selections.push(EdgeSelection::EdgesParallel([v[0], v[1], v[2]]));
    }
    if let Some(value) = pick(args, &["face-normal"])? {
        let v = as_f64_vec(value, Some(3), &format!("{op} 的 face-normal"))?;
        selections.push(EdgeSelection::FacesNormal([v[0], v[1], v[2]]));
    }
    if let Some(value) = pick(args, &["edge-point"])? {
        let v = as_f64_vec(value, Some(3), &format!("{op} 的 edge-point"))?;
        selections.push(EdgeSelection::EdgesNear([v[0], v[1], v[2]]));
    }
    if let Some(value) = pick(args, &["face-point"])? {
        let v = as_f64_vec(value, Some(3), &format!("{op} 的 face-point"))?;
        selections.push(EdgeSelection::FacesNear([v[0], v[1], v[2]]));
    }
    if let Some(value) = pick(args, &["edge-id"])? {
        selections.push(EdgeSelection::EdgesById(integer_list_arg(
            value,
            &format!("{op} 的 edge-id"),
        )?));
    }
    if let Some(value) = pick(args, &["face-id"])? {
        selections.push(EdgeSelection::FacesById(integer_list_arg(
            value,
            &format!("{op} 的 face-id"),
        )?));
    }
    if let Some(value) = pick(args, &["edge-index"])? {
        selections.push(EdgeSelection::EdgesByIndex(
            integer_list_arg(value, &format!("{op} 的 edge-index"))?
                .into_iter()
                .map(|index| index as usize)
                .collect(),
        ));
    }
    if let Some(value) = pick(args, &["face-index"])? {
        selections.push(EdgeSelection::FacesByIndex(
            integer_list_arg(value, &format!("{op} 的 face-index"))?
                .into_iter()
                .map(|index| index as usize)
                .collect(),
        ));
    }
    if let Some(value) = pick(args, &["edge-name"])? {
        let name = as_string(value, &format!("{op} 的 edge-name"))?;
        if let Some(axis) = named_edge_axis(name) {
            selections.push(EdgeSelection::EdgesParallel(axis));
        } else if let Some(normal) = named_normal(name) {
            selections.push(EdgeSelection::FacesNormal(normal));
        } else {
            return Err(fail(
                "VALUE_RANGE",
                format!("未知的 edge-name '{name}'。"),
                "可用：x/y/z/vertical、top、bottom、front、back、left、right、x+、x-、y+、y-、z+、z-。",
            ));
        }
    }
    if let Some(value) = pick(args, &["face-name"])? {
        let name = as_string(value, &format!("{op} 的 face-name"))?;
        let Some(normal) = named_normal(name) else {
            return Err(fail(
                "VALUE_RANGE",
                format!("未知的 face-name '{name}'。"),
                "可用：top、bottom、front、back、left、right、x+、x-、y+、y-、z+、z-。",
            ));
        };
        selections.push(EdgeSelection::FacesNormal(normal));
    }
    if selections.len() > 1 {
        return Err(fail(
            "ARG_CONFLICT",
            format!("{op} 一次只能给出一个选择器。"),
            "可用 :edge-axis、:face-normal、:edge-point、:face-point、:edge-id、:face-id、:edge-index、:face-index、:edge-name 或 :face-name 中的任意一个。",
        ));
    }
    Ok(selections.into_iter().next().unwrap_or(EdgeSelection::All))
}

fn join_type(kw: &str) -> Result<JoinKind, LingError> {
    match kw.to_ascii_lowercase().as_str() {
        "round" => Ok(JoinKind::Round),
        "miter" => Ok(JoinKind::Miter),
        "bevel" => Ok(JoinKind::Bevel),
        "square" => Ok(JoinKind::Square),
        _ => Err(fail(
            "VALUE_RANGE",
            format!("offset 的 join 类型无效：'{kw}'。"),
            "可用：round、miter、bevel、square。",
        )),
    }
}

/* ------------------------------- metrics helpers ------------------------------- */

fn collect_numbers(args: &Args, op: &str, min: usize) -> Result<Vec<f64>, LingError> {
    if args.pos.len() < min {
        return Err(fail(
            "ARG_COUNT",
            format!("{op} 至少需要 {min} 个参数。"),
            "请补充参数。",
        ));
    }
    args.pos
        .iter()
        .enumerate()
        .map(|(i, v)| as_number(v, &format!("{op} 的参数 #{}", i + 1)))
        .collect()
}

fn no_kw_numbers(args: &Args, op: &str, min: usize) -> Result<Vec<f64>, LingError> {
    no_kw(args, op)?;
    collect_numbers(args, op, min)
}

/* --------------------------------- arithmetic -------------------------------- */

fn vector_numeric(value: &Value, what: &str) -> Result<Vec<f64>, LingError> {
    as_f64_vec(value, None, what)
}

fn arithmetic_add(args: &Args) -> Result<Value, LingError> {
    no_kw(args, "+")?;
    if args.pos.is_empty() {
        return Err(fail("ARG_COUNT", "+ 至少需要 1 个参数。", ""));
    }
    let all_num = args.pos.iter().all(|v| matches!(v, Value::Number(_)));
    if all_num {
        let nums = collect_numbers(args, "+", 1)?;
        return Ok(Value::Number(nums.iter().sum()));
    }
    let all_vec = args.pos.iter().all(|v| matches!(v, Value::Vector(_)));
    if !all_vec {
        return Err(fail(
            "TYPE_ERROR",
            "+ 不能混合数字和向量。",
            "请让所有参数都是数字，或都是同维向量。",
        ));
    }
    let vecs: Vec<Vec<f64>> = args
        .pos
        .iter()
        .enumerate()
        .map(|(i, v)| vector_numeric(v, &format!("+ 的参数 #{}", i + 1)))
        .collect::<Result<_, _>>()?;
    let len = vecs[0].len();
    if vecs.iter().any(|v| v.len() != len) {
        return Err(fail(
            "TYPE_ERROR",
            "+ 的向量维度不一致。",
            "请使用相同维度的向量。",
        ));
    }
    let out = (0..len)
        .map(|i| Value::Number(vecs.iter().map(|v| v[i]).sum()))
        .collect();
    Ok(Value::Vector(out))
}

fn arithmetic_sub(args: &Args) -> Result<Value, LingError> {
    no_kw(args, "-")?;
    if args.pos.is_empty() {
        return Err(fail("ARG_COUNT", "- 至少需要 1 个参数。", ""));
    }
    let all_num = args.pos.iter().all(|v| matches!(v, Value::Number(_)));
    if all_num {
        let nums = collect_numbers(args, "-", 1)?;
        if nums.len() == 1 {
            return Ok(Value::Number(-nums[0]));
        }
        let mut acc = nums[0];
        for n in &nums[1..] {
            acc -= *n;
        }
        return Ok(Value::Number(acc));
    }
    let all_vec = args.pos.iter().all(|v| matches!(v, Value::Vector(_)));
    if !all_vec {
        return Err(fail(
            "TYPE_ERROR",
            "- 不能混合数字和向量。",
            "请让所有参数都是同维向量。",
        ));
    }
    let vecs: Vec<Vec<f64>> = args
        .pos
        .iter()
        .enumerate()
        .map(|(i, v)| vector_numeric(v, &format!("- 的参数 #{}", i + 1)))
        .collect::<Result<_, _>>()?;
    let len = vecs[0].len();
    if vecs.iter().any(|v| v.len() != len) {
        return Err(fail(
            "TYPE_ERROR",
            "- 的向量维度不一致。",
            "请使用相同维度。",
        ));
    }
    if vecs.len() == 1 {
        return Ok(Value::Vector(
            vecs[0].iter().map(|x| Value::Number(-x)).collect(),
        ));
    }
    let out = (0..len)
        .map(|i| {
            let mut acc = vecs[0][i];
            for v in &vecs[1..] {
                acc -= v[i];
            }
            Value::Number(acc)
        })
        .collect();
    Ok(Value::Vector(out))
}

fn arithmetic_mul(args: &Args) -> Result<Value, LingError> {
    no_kw(args, "*")?;
    if args.pos.is_empty() {
        return Err(fail("ARG_COUNT", "* 至少需要 1 个参数。", ""));
    }
    let mut acc = args.pos[0].clone();
    for (i, b) in args.pos.iter().enumerate().skip(1) {
        acc = match (&acc, b) {
            (Value::Number(a), Value::Number(c)) => Value::Number(a * c),
            (Value::Number(a), Value::Vector(items)) => {
                let mut out = Vec::with_capacity(items.len());
                for (k, item) in items.iter().enumerate() {
                    out.push(Value::Number(
                        *a * as_number(item, &format!("* 的向量[{k}]"))?,
                    ));
                }
                Value::Vector(out)
            }
            (Value::Vector(items), Value::Number(c)) => {
                let mut out = Vec::with_capacity(items.len());
                for (k, item) in items.iter().enumerate() {
                    out.push(Value::Number(
                        as_number(item, &format!("* 的向量[{k}]"))? * c,
                    ));
                }
                Value::Vector(out)
            }
            (Value::Vector(_), Value::Vector(_)) => {
                return Err(fail(
                    "TYPE_ERROR",
                    "两个向量不能直接相乘。",
                    "标量乘法用 (* 2 [x y z])；点积用 (dot a b)，叉积用 (cross a b)。",
                ))
            }
            (_, other) => {
                return Err(type_error(
                    &format!("* 的第 {} 个参数", i + 1),
                    other,
                    "数字或向量",
                ))
            }
        };
    }
    Ok(acc)
}

fn arithmetic_div(args: &Args) -> Result<Value, LingError> {
    no_kw(args, "/")?;
    if args.pos.len() < 2 {
        return Err(fail("ARG_COUNT", "/ 至少需要 2 个参数。", ""));
    }
    let mut acc = args.pos[0].clone();
    for b in args.pos.iter().skip(1) {
        acc = match (&acc, b) {
            (Value::Number(a), Value::Number(c)) => {
                if *c == 0.0 {
                    return Err(fail(
                        "DIVISION_BY_ZERO",
                        "除数不能为 0。",
                        "检查分母表达式。",
                    ));
                }
                Value::Number(a / c)
            }
            (Value::Vector(items), Value::Number(c)) => {
                if *c == 0.0 {
                    return Err(fail(
                        "DIVISION_BY_ZERO",
                        "除数不能为 0。",
                        "检查分母表达式。",
                    ));
                }
                let mut out = Vec::with_capacity(items.len());
                for (k, item) in items.iter().enumerate() {
                    out.push(Value::Number(
                        as_number(item, &format!("/ 的向量[{k}]"))? / c,
                    ));
                }
                Value::Vector(out)
            }
            _ => {
                return Err(fail(
                    "TYPE_ERROR",
                    "除法只支持数字/数字或向量/数字。",
                    "例如 (/ w 2) 或 (/ [x y z] 2)。",
                ))
            }
        };
    }
    Ok(acc)
}

fn unary(args: &Args, op: &str, f: impl Fn(f64) -> f64) -> Result<Value, LingError> {
    let nums = no_kw_numbers(args, op, 1)?;
    if nums.len() != 1 {
        return Err(fail("ARG_COUNT", format!("{op} 需要 1 个数字参数。"), ""));
    }
    Ok(Value::Number(f(nums[0])))
}

fn binary(args: &Args, op: &str, f: impl Fn(f64, f64) -> f64) -> Result<Value, LingError> {
    let nums = no_kw_numbers(args, op, 2)?;
    if nums.len() != 2 {
        return Err(fail("ARG_COUNT", format!("{op} 需要 2 个数字参数。"), ""));
    }
    Ok(Value::Number(f(nums[0], nums[1])))
}

fn deep_equal(a: &Value, b: &Value) -> Result<bool, LingError> {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => Ok(x == y),
        (Value::Bool(x), Value::Bool(y)) => Ok(x == y),
        (Value::Str(x), Value::Str(y)) => Ok(x == y),
        (Value::Null, Value::Null) => Ok(true),
        (Value::Vector(x), Value::Vector(y)) => {
            if x.len() != y.len() {
                return Ok(false);
            }
            for (xa, ya) in x.iter().zip(y.iter()) {
                if !deep_equal(xa, ya)? {
                    return Ok(false);
                }
            }
            Ok(true)
        }
        (Value::Solid(_), _)
        | (Value::Section(_), _)
        | (_, Value::Solid(_))
        | (_, Value::Section(_)) => Err(fail(
            "TYPE_ERROR",
            "不能直接比较几何体。",
            "请比较数值属性（如包围盒、体积）或分别渲染查看。",
        )),
        _ => Ok(false),
    }
}

fn compare_numbers(
    args: &Args,
    op: &str,
    f: impl Fn(f64, f64) -> bool,
) -> Result<Value, LingError> {
    let nums = no_kw_numbers(args, op, 2)?;
    for pair in nums.windows(2) {
        if !f(pair[0], pair[1]) {
            return Ok(Value::Bool(false));
        }
    }
    Ok(Value::Bool(true))
}

/* --------------------------------- dispatch --------------------------------- */

pub fn call_builtin(kernel: &dyn Kernel, def: &BuiltinDef, args: Args) -> Result<Value, LingError> {
    if def.group == "math" && !args.kw.is_empty() {
        return Err(fail(
            "UNKNOWN_KEYWORD",
            format!("{} 不接受关键字参数。", def.name),
            "",
        ));
    }
    match def.name {
        "import-obj" | "import-glb" => {
            let op = if def.name == "import-glb" {
                "import-glb"
            } else {
                "import-obj"
            };
            let allowed = if op == "import-glb" {
                &[
                    "name",
                    "color",
                    "material",
                    "translate",
                    "rotate",
                    "scale",
                    "split",
                ][..]
            } else {
                &["name", "color", "material", "translate", "rotate", "scale"][..]
            };
            unknown_kw(&args, allowed, op)?;
            if args.pos.len() != 1 {
                return Err(fail(
                    "ARG_COUNT",
                    format!("{op} 需要 1 个位置参数：文件路径。"),
                    format!(
                        "例如 ({op} \"examples/assets/robot.{}\")。",
                        if op == "import-glb" { "glb" } else { "obj" }
                    ),
                ));
            }
            let raw_path = as_string(&args.pos[0], &format!("{op} 的路径"))?.to_string();
            let path = resolve_asset_path(&raw_path);
            if op == "import-glb" && as_bool_kw(&args, &["split"], false, "import-glb 的 split")? {
                let base_name = match pick(&args, &["name"])? {
                    Some(value) => Some(as_string(value, "import-glb 的 name")?.to_string()),
                    None => None,
                };
                let nodes = load_glb_nodes(&path).map_err(|message| {
                    fail("LOAD_ERROR", message, "请确认 GLB 路径和文件内容有效。")
                })?;
                let mut parts = Vec::with_capacity(nodes.len());
                for node in nodes {
                    let name = match &base_name {
                        Some(prefix) => format!("{prefix}/{}", node.name),
                        None => node.name,
                    };
                    let part = mesh_part_from_args_named(&args, &path, node.mesh, op, Some(name))?;
                    if let Value::Painted(part) = part {
                        parts.push((*part).clone());
                    }
                }
                return Ok(Value::Scene(Arc::new(parts)));
            }
            let mesh = if op == "import-glb" {
                load_glb(&path).map_err(|message| {
                    fail("LOAD_ERROR", message, "请确认 GLB 路径和文件内容有效。")
                })?
            } else {
                load_obj(&path).map_err(|message| {
                    fail("LOAD_ERROR", message, "请确认 OBJ 路径和文件内容有效。")
                })?
            };
            mesh_part_from_args(&args, &path, mesh, op)
        }
        "import-step" => {
            no_kw(&args, "import-step")?;
            if args.pos.len() != 1 {
                return Err(fail(
                    "ARG_COUNT",
                    "import-step 需要 1 个参数：STEP 文件路径字符串。",
                    "例如 (import-step \"part.step\")。",
                ));
            }
            let path = as_string(&args.pos[0], "import-step 的路径")?;
            let bytes = std::fs::read(path).map_err(|err| {
                fail(
                    "LOAD_ERROR",
                    format!("无法读取 STEP 文件 '{path}'：{err}"),
                    "相对路径相对于进程工作目录；请确认文件存在且可读。",
                )
            })?;
            let solids = kernel.import_step(&bytes)?;
            if solids.is_empty() {
                return Err(fail(
                    "EMPTY_MODEL",
                    format!("STEP 文件 '{path}' 没有实体。"),
                    "确认文件包含 Solid 实体，而不是只有表面或线框。",
                ));
            }
            if solids.len() == 1 {
                Ok(Value::Solid(solids.into_iter().next().unwrap()))
            } else {
                let refs: Vec<&SolidShape> = solids.iter().collect();
                Ok(Value::Solid(kernel.union_solids(&refs)))
            }
        }
        "variant" => {
            unknown_kw(&args, &[], "variant")?;
            if args.pos.is_empty() {
                return Err(fail(
                    "ARG_COUNT",
                    "variant 至少需要标签字符串。",
                    "例如 (variant \"Some\" 1)。",
                ));
            }
            let tag = as_string(&args.pos[0], "variant 的标签")?;
            let mut items = Vec::with_capacity(args.pos.len());
            items.push(Value::Str(tag.to_string()));
            items.extend(args.pos[1..].iter().cloned());
            Ok(Value::Vector(items))
        }
        "variant-tag" => {
            unknown_kw(&args, &[], "variant-tag")?;
            if args.pos.len() != 1 {
                return Err(fail(
                    "ARG_COUNT",
                    "variant-tag 需要 1 个变体值。",
                    "例如 (variant-tag value)。",
                ));
            }
            let items = variant_items(&args.pos[0], "variant-tag")?;
            Ok(Value::Str(match &items[0] {
                Value::Str(tag) => tag.clone(),
                _ => unreachable!("variant_items guarantees a string tag"),
            }))
        }
        "variant-field" => {
            unknown_kw(&args, &[], "variant-field")?;
            if args.pos.len() != 2 {
                return Err(fail(
                    "ARG_COUNT",
                    "variant-field 需要变体值和从 0 开始的字段序号。",
                    "例如 (variant-field value 0)。",
                ));
            }
            let items = variant_items(&args.pos[0], "variant-field")?;
            let index = as_number(&args.pos[1], "variant-field 的 index")?;
            if !index.is_finite() || index < 0.0 || index.fract() != 0.0 {
                return Err(fail(
                    "VALUE_RANGE",
                    "variant-field 的 index 必须是非负整数。",
                    "例如 0 表示第一个字段。",
                ));
            }
            let index = index as usize;
            if index + 1 >= items.len() {
                return Err(fail(
                    "INDEX_RANGE",
                    format!(
                        "variant-field 的 index 超出变体字段数量（共 {} 个字段）。",
                        items.len().saturating_sub(1)
                    ),
                    "字段从 0 开始编号。",
                ));
            }
            Ok(items[index + 1].clone())
        }
        "box" => {
            unknown_kw(&args, &["size", "center"], "box")?;
            let size = size_arg(&args, 3, "box")?;
            for (i, v) in size.iter().enumerate() {
                if *v <= 0.0 {
                    return Err(fail(
                        "VALUE_RANGE",
                        format!("box 的 size[{i}] 必须大于 0，得到 {v}。"),
                        "请使用正尺寸。",
                    ));
                }
            }
            let center = as_bool_kw(&args, &["center"], false, "box 的 center")?;
            Ok(Value::Solid(
                kernel.cube_solid([size[0], size[1], size[2]], center),
            ))
        }
        "square" => {
            unknown_kw(&args, &["size", "center"], "square")?;
            let size = size_arg(&args, 2, "square")?;
            for (i, v) in size.iter().enumerate() {
                if *v <= 0.0 {
                    return Err(fail(
                        "VALUE_RANGE",
                        format!("square 的 size[{i}] 必须大于 0，得到 {v}。"),
                        "请使用正尺寸。",
                    ));
                }
            }
            let center = as_bool_kw(&args, &["center"], false, "square 的 center")?;
            Ok(Value::Section(
                kernel.square_section([size[0], size[1]], center),
            ))
        }
        "cylinder" | "cone" => {
            let op = def.name;
            unknown_kw(
                &args,
                &["h", "height", "r", "radius", "r1", "r2", "seg", "center"],
                op,
            )?;
            let mut h = args.pos.get(0).cloned();
            let mut r1 = args.pos.get(1).cloned();
            let mut r2 = args.pos.get(2).cloned();
            if args.pos.len() > 3 {
                return Err(fail(
                    "ARG_COUNT",
                    format!("{op} 最多接受 3 个位置参数：h、r、r2。"),
                    "用 :center 设置居中，用 :seg 设置段数。",
                ));
            }
            if let Some(v) = pick(&args, &["h", "height"])? {
                if h.is_some() {
                    return Err(fail(
                        "DUPLICATE_ARG",
                        format!("{op} 同时给出了位置高度和 :h。"),
                        "只保留一种写法。",
                    ));
                }
                h = Some(v.clone());
            }
            if let Some(v) = pick(&args, &["r", "radius", "r1"])? {
                if r1.is_some() {
                    return Err(fail(
                        "DUPLICATE_ARG",
                        format!("{op} 同时给出了位置半径和 :r。"),
                        "只保留一种写法。",
                    ));
                }
                r1 = Some(v.clone());
            }
            if let Some(v) = pick(&args, &["r2"])? {
                if r2.is_some() {
                    return Err(fail(
                        "DUPLICATE_ARG",
                        format!("{op} 同时给出了位置 r2 和 :r2。"),
                        "只保留一种写法。",
                    ));
                }
                r2 = Some(v.clone());
            }
            let h_value = h.ok_or_else(|| {
                fail(
                    "ARG_COUNT",
                    format!("{op} 缺少高度 h。"),
                    "例如 (cylinder 20 5)。",
                )
            })?;
            let r1_value = r1.ok_or_else(|| {
                fail(
                    "ARG_COUNT",
                    format!("{op} 缺少半径 r。"),
                    "例如 (cylinder 20 5)。",
                )
            })?;
            let h = positive(&h_value, &format!("{op} 的 h"))?;
            let r1 = positive(&r1_value, &format!("{op} 的 r"))?;
            let r2 = match r2 {
                Some(v) => nonneg(&v, &format!("{op} 的 r2"))?,
                None => {
                    if op == "cone" {
                        0.0
                    } else {
                        r1
                    }
                }
            };
            if r1 == 0.0 && r2 == 0.0 {
                return Err(fail(
                    "VALUE_RANGE",
                    format!("{op} 的底半径和顶半径不能同时为 0。"),
                    "",
                ));
            }
            let center = as_bool_kw(&args, &["center"], false, &format!("{op} 的 center"))?;
            let seg = seg_arg(&args, 64, 3, 512)?;
            Ok(Value::Solid(kernel.cylinder_solid(h, r1, r2, seg, center)))
        }
        "sphere" => {
            unknown_kw(&args, &["r", "radius", "seg"], "sphere")?;
            if args.pos.len() > 1 {
                return Err(fail("ARG_COUNT", "sphere 只需要 1 个位置参数：r。", ""));
            }
            let r_value = match (args.pos.get(0), pick(&args, &["r", "radius"])?) {
                (Some(_), Some(_)) => {
                    return Err(fail(
                        "DUPLICATE_ARG",
                        "sphere 同时给出了位置 r 和 :r。",
                        "只保留一种写法。",
                    ))
                }
                (Some(v), None) => v.clone(),
                (None, Some(v)) => v.clone(),
                (None, None) => {
                    return Err(fail(
                        "ARG_COUNT",
                        "sphere 缺少半径 r。",
                        "例如 (sphere 10)。",
                    ))
                }
            };
            let r = positive(&r_value, "sphere 的 r")?;
            let seg = seg_arg(&args, 64, 3, 512)?;
            Ok(Value::Solid(kernel.sphere_solid(r, seg)))
        }
        "torus" => {
            unknown_kw(&args, &["r", "r2", "seg"], "torus")?;
            if args.pos.len() > 2 {
                return Err(fail(
                    "ARG_COUNT",
                    "torus 最多接受 2 个位置参数：r、r2。",
                    "",
                ));
            }
            let r_value = match (args.pos.get(0), pick(&args, &["r"])?) {
                (Some(_), Some(_)) => {
                    return Err(fail(
                        "DUPLICATE_ARG",
                        "torus 同时给出了位置 r 和 :r。",
                        "只保留一种写法。",
                    ))
                }
                (Some(v), None) => v.clone(),
                (None, Some(v)) => v.clone(),
                (None, None) => Value::Number(20.0),
            };
            let r2_value = match (args.pos.get(1), pick(&args, &["r2"])?) {
                (Some(_), Some(_)) => {
                    return Err(fail(
                        "DUPLICATE_ARG",
                        "torus 同时给出了位置 r2 和 :r2。",
                        "只保留一种写法。",
                    ))
                }
                (Some(v), None) => v.clone(),
                (None, Some(v)) => v.clone(),
                (None, None) => Value::Number(4.0),
            };
            let r = positive(&r_value, "torus 的 r")?;
            let r2 = positive(&r2_value, "torus 的 r2")?;
            if !(r > r2) {
                return Err(fail(
                    "VALUE_RANGE",
                    "torus 需要 r > r2，否则截面会穿过旋转轴。",
                    "增大主半径或减小管半径。",
                ));
            }
            let seg = seg_arg(&args, 64, 3, 512)?;
            Ok(Value::Solid(kernel.torus_solid(r, r2, seg)))
        }
        "circle" => {
            unknown_kw(&args, &["r", "radius", "seg"], "circle")?;
            if args.pos.len() > 1 {
                return Err(fail("ARG_COUNT", "circle 只需要 1 个位置参数：r。", ""));
            }
            let r_value = match (args.pos.get(0), pick(&args, &["r", "radius"])?) {
                (Some(_), Some(_)) => {
                    return Err(fail(
                        "DUPLICATE_ARG",
                        "circle 同时给出了位置 r 和 :r。",
                        "只保留一种写法。",
                    ))
                }
                (Some(v), None) => v.clone(),
                (None, Some(v)) => v.clone(),
                (None, None) => {
                    return Err(fail(
                        "ARG_COUNT",
                        "circle 缺少半径 r。",
                        "例如 (circle 5)。",
                    ))
                }
            };
            let r = positive(&r_value, "circle 的 r")?;
            let seg = seg_arg(&args, 64, 3, 512)?;
            Ok(Value::Section(kernel.circle_section(r, seg)))
        }
        "poly" => {
            no_kw(&args, "poly")?;
            if args.pos.is_empty() {
                return Err(fail(
                    "ARG_COUNT",
                    "poly 至少需要一个轮廓。",
                    "例如 (poly [[0 0] [10 0] [10 10]])。",
                ));
            }
            let contours: Vec<Vec<[f64; 2]>>;
            if args.pos.len() == 1 {
                let a = &args.pos[0];
                let items = match a {
                    Value::Vector(items) => items,
                    _ => return Err(type_error("poly 的参数", a, "顶点列表")),
                };
                if looks_like_contour(a) {
                    contours = vec![points_arg(a, "poly 轮廓")?];
                } else if !items.is_empty() && items.iter().all(looks_like_contour) {
                    contours = items
                        .iter()
                        .enumerate()
                        .map(|(i, c)| points_arg(c, &format!("poly 轮廓 #{}", i + 1)))
                        .collect::<Result<_, _>>()?;
                } else {
                    return Err(fail(
                        "VALUE_RANGE",
                        "poly 的顶点格式不正确。",
                        "例如 (poly [[0 0] [10 0] [10 10]])。",
                    ));
                }
            } else if args.pos.len() >= 3 && args.pos.iter().all(looks_like_point) {
                contours = vec![points_arg(&Value::Vector(args.pos.clone()), "poly 轮廓")?];
            } else if args.pos.iter().all(looks_like_contour) {
                contours = args
                    .pos
                    .iter()
                    .enumerate()
                    .map(|(i, c)| points_arg(c, &format!("poly 轮廓 #{}", i + 1)))
                    .collect::<Result<_, _>>()?;
            } else {
                return Err(fail(
                    "ARG_COUNT",
                    "poly 的写法应为 (poly [[x y] [x y] ...])。",
                    "也可以把每个 [x y] 作为单独的位置参数。",
                ));
            }
            Ok(Value::Section(kernel.poly_section(&contours)))
        }
        "extrude" => {
            unknown_kw(
                &args,
                &[
                    "h",
                    "height",
                    "twist",
                    "scale",
                    "center",
                    "div",
                    "divisions",
                ],
                "extrude",
            )?;
            let Some(profile_value) = args.pos.get(0) else {
                return Err(fail(
                    "ARG_COUNT",
                    "extrude 需要二维截面作为第一个参数。",
                    "",
                ));
            };
            let section = as_section(profile_value, "extrude 的 profile")?;
            if args.pos.len() > 2 {
                return Err(fail(
                    "ARG_COUNT",
                    "extrude 只接受 profile 和可选的 h 两个位置参数。",
                    "",
                ));
            }
            let mut h = args.pos.get(1).cloned();
            if let Some(v) = pick(&args, &["h", "height"])? {
                if h.is_some() {
                    return Err(fail(
                        "DUPLICATE_ARG",
                        "extrude 同时给出了位置高度和 :h。",
                        "只保留一种写法。",
                    ));
                }
                h = Some(v.clone());
            }
            let h_value = h.ok_or_else(|| {
                fail(
                    "ARG_COUNT",
                    "extrude 缺少高度 h。",
                    "例如 (extrude (circle 5) :h 10)。",
                )
            })?;
            let h = positive(&h_value, "extrude 的 h")?;
            let twist = match pick(&args, &["twist"])? {
                Some(v) => as_number(v, "extrude 的 twist")?,
                None => 0.0,
            };
            let (sx, sy) = match pick(&args, &["scale"])? {
                Some(Value::Number(n)) => {
                    if *n <= 0.0 {
                        return Err(fail("VALUE_RANGE", "extrude 的 scale 必须大于 0。", ""));
                    }
                    (*n, *n)
                }
                Some(Value::Vector(_)) => {
                    let v = as_f64_vec(args.kw.get("scale").unwrap(), Some(2), "extrude 的 scale")?;
                    if v.iter().any(|x| *x <= 0.0) {
                        return Err(fail(
                            "VALUE_RANGE",
                            "extrude 的 scale 每个分量都必须大于 0。",
                            "",
                        ));
                    }
                    (v[0], v[1])
                }
                Some(other) => return Err(type_error("extrude 的 scale", other, "正数或 [sx sy]")),
                None => (1.0, 1.0),
            };
            let center = as_bool_kw(&args, &["center"], false, "extrude 的 center")?;
            let div = match pick(&args, &["div", "divisions"])? {
                Some(v) => as_int(v, "extrude 的 div", 0, 1000)? as i32,
                None => 0,
            };
            Ok(Value::Solid(
                kernel.extrude(section, h, center, div, twist, sx, sy),
            ))
        }
        "revolve" => {
            unknown_kw(&args, &["angle", "a", "seg"], "revolve")?;
            let Some(profile_value) = args.pos.get(0) else {
                return Err(fail(
                    "ARG_COUNT",
                    "revolve 需要二维截面作为第一个参数。",
                    "",
                ));
            };
            let section = as_section(profile_value, "revolve 的 profile")?;
            if args.pos.len() > 2 {
                return Err(fail(
                    "ARG_COUNT",
                    "revolve 只接受 profile 和可选的 angle 两个位置参数。",
                    "",
                ));
            }
            let mut angle = args.pos.get(1).cloned();
            if let Some(v) = pick(&args, &["angle", "a"])? {
                if angle.is_some() {
                    return Err(fail(
                        "DUPLICATE_ARG",
                        "revolve 同时给出了位置角度和 :angle。",
                        "只保留一种写法。",
                    ));
                }
                angle = Some(v.clone());
            }
            let angle = match angle {
                Some(v) => as_number(&v, "revolve 的 angle")?,
                None => 360.0,
            };
            if angle == 0.0 {
                return Err(fail(
                    "VALUE_RANGE",
                    "revolve 的 angle 不能为 0。",
                    "请给它一个非零角度。",
                ));
            }
            let seg = seg_arg(&args, 64, 3, 512)?;
            Ok(Value::Solid(kernel.revolve(section, seg, angle)))
        }
        "loft" => {
            unknown_kw(&args, &["z", "ruled"], "loft")?;
            if args.pos.len() < 2 {
                return Err(fail(
                    "ARG_COUNT",
                    "loft 至少需要 2 个截面参数。",
                    "例如 (loft (square [10 10]) (square [20 20]) :z [0 10])。",
                ));
            }
            let sections = args
                .pos
                .iter()
                .map(|value| as_section(value, "loft 的截面"))
                .collect::<Result<Vec<_>, _>>()?;
            let Some(z_value) = pick(&args, &["z"])? else {
                return Err(fail(
                    "ARG_COUNT",
                    "loft 需要通过 :z 指定每个截面的高度。",
                    "例如 :z [0 10]。",
                ));
            };
            let heights = as_f64_vec(z_value, None, "loft 的 z")?;
            if heights.len() != sections.len() {
                return Err(fail(
                    "ARG_COUNT",
                    format!(
                        "loft 的 :z 有 {} 个高度，但给出了 {} 个截面。",
                        heights.len(),
                        sections.len()
                    ),
                    "每个截面都需要一个高度。",
                ));
            }
            let ruled = as_bool_kw(&args, &["ruled"], false, "loft 的 ruled")?;
            Ok(Value::Solid(
                kernel.loft_sections(&sections, &heights, ruled)?,
            ))
        }
        "sweep" => {
            unknown_kw(&args, &["path", "frame", "up"], "sweep")?;
            if args.pos.len() != 1 {
                return Err(fail(
                    "ARG_COUNT",
                    "sweep 需要 1 个截面作为位置参数。",
                    "例如 (sweep (circle 2) :path [[0 0 0] [0 0 10]])。",
                ));
            }
            let section = as_section(&args.pos[0], "sweep 的 profile")?;
            let Some(path_value) = pick(&args, &["path"])? else {
                return Err(fail(
                    "ARG_COUNT",
                    "sweep 需要通过 :path 指定三维路径。",
                    "例如 :path [[0 0 0] [0 0 10]]。",
                ));
            };
            let path = path_points_arg(path_value, "sweep 的 path")?;
            let frame_name = match pick(&args, &["frame"])? {
                Some(Value::Str(name)) => name.as_str(),
                Some(other) => {
                    return Err(type_error(
                        "sweep 的 frame",
                        other,
                        "\"fixed\"、\"torsion\" 或 \"up\"",
                    ))
                }
                None => "fixed",
            };
            let frame = match frame_name {
                "fixed" => SweepFrame::Fixed,
                "torsion" => SweepFrame::Torsion,
                "up" => {
                    let up = match pick(&args, &["up"])? {
                        Some(value) => {
                            let v = as_f64_vec(value, Some(3), "sweep 的 up")?;
                            [v[0], v[1], v[2]]
                        }
                        None => [0.0, 0.0, 1.0],
                    };
                    if up.iter().all(|v| *v == 0.0) {
                        return Err(fail("VALUE_RANGE", "sweep 的 up 不能是零向量。", ""));
                    }
                    SweepFrame::Up(up)
                }
                other => {
                    return Err(fail(
                        "VALUE_RANGE",
                        format!("sweep 的 frame 不支持 \"{other}\"。"),
                        "可用值：\"fixed\"、\"torsion\"、\"up\"。",
                    ))
                }
            };
            if !matches!(frame, SweepFrame::Up(_)) && pick(&args, &["up"])?.is_some() {
                return Err(fail(
                    "DUPLICATE_ARG",
                    "sweep 只有 :frame \"up\" 时才能使用 :up。",
                    "",
                ));
            }
            Ok(Value::Solid(kernel.sweep_section(section, &path, frame)?))
        }
        "hole" => {
            unknown_kw(
                &args,
                &[
                    "r",
                    "radius",
                    "depth",
                    "h",
                    "at",
                    "axis",
                    "through",
                    "cbore",
                    "csink",
                    "countersink",
                    "seg",
                ],
                "hole",
            )?;
            if args.pos.len() != 1 {
                return Err(fail(
                    "ARG_COUNT",
                    "hole 需要 1 个实体作为位置参数。",
                    "例如 (hole (box [20 20 20]) :r 3 :depth 10 :at [10 10 20])。",
                ));
            }
            let solid = as_solid(&args.pos[0], "hole 的 solid")?;
            let r = match pick(&args, &["r", "radius"])? {
                Some(value) => positive(value, "hole 的 r")?,
                None => return Err(fail("ARG_COUNT", "hole 缺少半径 :r。", "例如 :r 3。")),
            };
            let at = match pick(&args, &["at"])? {
                Some(value) => {
                    let v = as_f64_vec(value, Some(3), "hole 的 at")?;
                    [v[0], v[1], v[2]]
                }
                None => {
                    return Err(fail(
                        "ARG_COUNT",
                        "hole 缺少开口点 :at。",
                        "例如 :at [10 10 20]。",
                    ))
                }
            };
            let axis = match pick(&args, &["axis"])? {
                Some(value) => {
                    let v = as_f64_vec(value, Some(3), "hole 的 axis")?;
                    [v[0], v[1], v[2]]
                }
                None => [0.0, 0.0, 1.0],
            };
            let axis = {
                let len = (axis[0] * axis[0] + axis[1] * axis[1] + axis[2] * axis[2]).sqrt();
                if !len.is_finite() || len <= 1e-12 {
                    return Err(fail("VALUE_RANGE", "hole 的 axis 不能是零向量。", ""));
                }
                [axis[0] / len, axis[1] / len, axis[2] / len]
            };
            let through = as_bool_kw(&args, &["through"], false, "hole 的 through")?;
            let depth = match pick(&args, &["depth", "h"])? {
                Some(value) => Some(positive(value, "hole 的 depth")?),
                None => None,
            };
            if through && depth.is_some() {
                return Err(fail(
                    "DUPLICATE_ARG",
                    "hole 同时给出了 :through true 和 :depth。",
                    "通孔不需要深度；盲孔不需要 through。",
                ));
            }
            let depth = if through {
                None
            } else {
                Some(depth.ok_or_else(|| {
                    fail(
                        "ARG_COUNT",
                        "hole 缺少 :depth，或应指定 :through true。",
                        "",
                    )
                })?)
            };
            let cbore = match pick(&args, &["cbore"])? {
                Some(value) => {
                    let v = as_f64_vec(value, Some(2), "hole 的 cbore")?;
                    if v[0] <= r || v[1] <= 0.0 {
                        return Err(fail(
                            "VALUE_RANGE",
                            "hole 的 cbore 需要 [更大的沉孔半径, 正的深度]。",
                            "",
                        ));
                    }
                    Some((v[0], v[1]))
                }
                None => None,
            };
            if let (Some((_, cbore_depth)), Some(depth)) = (cbore, depth) {
                if cbore_depth >= depth {
                    return Err(fail(
                        "VALUE_RANGE",
                        "hole 的 cbore 深度必须小于孔深度。",
                        "",
                    ));
                }
            }
            let csink = match pick(&args, &["csink", "countersink"])? {
                Some(value) => {
                    let v = as_f64_vec(value, Some(2), "hole 的 csink")?;
                    if v[0] <= r || v[1] <= 0.0 {
                        return Err(fail(
                            "VALUE_RANGE",
                            "hole 的 csink 需要 [更大的开口半径, 正的深度]。",
                            "",
                        ));
                    }
                    Some((v[0], v[1]))
                }
                None => None,
            };
            if cbore.is_some() && csink.is_some() {
                return Err(fail(
                    "ARG_CONFLICT",
                    "hole 不能同时使用 :cbore 和 :csink。",
                    "只保留一种沉孔形式。",
                ));
            }
            if let (Some((_, csink_depth)), Some(depth)) = (csink, depth) {
                if csink_depth >= depth {
                    return Err(fail(
                        "VALUE_RANGE",
                        "hole 的 csink 深度必须小于孔深度。",
                        "",
                    ));
                }
            }
            let seg = seg_arg(&args, 64, 3, 512)?;
            let hole_len = match depth {
                Some(depth) => depth,
                None => match kernel.solid_bounding_box(solid) {
                    Some((min, max)) => {
                        let dx = max[0] - min[0];
                        let dy = max[1] - min[1];
                        let dz = max[2] - min[2];
                        (dx * dx + dy * dy + dz * dz).sqrt() * 2.0 + 1.0
                    }
                    None => {
                        return Err(fail(
                            "GEOMETRY_ERROR",
                            "hole 无法计算通孔长度：实体边界为空。",
                            "",
                        ))
                    }
                },
            };
            if let Some((_, csink_depth)) = csink {
                if csink_depth >= hole_len {
                    return Err(fail(
                        "VALUE_RANGE",
                        "hole 的 csink 深度必须小于整个孔深度。",
                        "",
                    ));
                }
            }
            let eps = 1e-3;
            let base = [
                at[0] + axis[0] * eps,
                at[1] + axis[1] * eps,
                at[2] + axis[2] * eps,
            ];
            let euler = z_axis_euler([-axis[0], -axis[1], -axis[2]], "hole 的 inward axis")?;
            let cutter = |radius: f64, length: f64| {
                let cylinder = kernel.cylinder_solid(length + eps, radius, radius, seg, false);
                let rotated = kernel.rotate_solid(&cylinder, euler);
                kernel.translate_solid(&rotated, base)
            };
            let mut shapes = vec![solid];
            let hole_cutter = cutter(r, hole_len);
            shapes.push(&hole_cutter);
            let cbore_cutter = cbore.map(|(radius, length)| cutter(radius, length));
            if let Some(cutter) = cbore_cutter.as_ref() {
                shapes.push(cutter);
            }
            let csink_cutter = csink.map(|(radius, length)| {
                let cone = kernel.cylinder_solid(length + eps, radius, r, seg, false);
                let rotated = kernel.rotate_solid(&cone, euler);
                kernel.translate_solid(&rotated, base)
            });
            if let Some(cutter) = csink_cutter.as_ref() {
                shapes.push(cutter);
            }
            Ok(Value::Solid(kernel.subtract_solids(&shapes)))
        }
        "thread" => {
            unknown_kw(
                &args,
                &[
                    "r", "radius", "pitch", "depth", "h", "at", "axis", "through", "tooth", "seg",
                ],
                "thread",
            )?;
            if args.pos.len() != 1 {
                return Err(fail(
                    "ARG_COUNT",
                    "thread 需要 1 个实体作为位置参数。",
                    "例如 (thread (box [20 20 20]) :r 3 :pitch 1.5 :depth 10 :at [10 10 20])。",
                ));
            }
            let solid = as_solid(&args.pos[0], "thread 的 solid")?;
            let r = match pick(&args, &["r", "radius"])? {
                Some(value) => positive(value, "thread 的 r")?,
                None => return Err(fail("ARG_COUNT", "thread 缺少大径半径 :r。", "例如 :r 3。")),
            };
            let pitch = match pick(&args, &["pitch"])? {
                Some(value) => positive(value, "thread 的 pitch")?,
                None => {
                    return Err(fail(
                        "ARG_COUNT",
                        "thread 缺少螺距 :pitch。",
                        "例如 :pitch 1.5。",
                    ))
                }
            };
            let at = match pick(&args, &["at"])? {
                Some(value) => {
                    let v = as_f64_vec(value, Some(3), "thread 的 at")?;
                    [v[0], v[1], v[2]]
                }
                None => {
                    return Err(fail(
                        "ARG_COUNT",
                        "thread 缺少开口点 :at。",
                        "例如 :at [10 10 20]。",
                    ))
                }
            };
            let axis = match pick(&args, &["axis"])? {
                Some(value) => {
                    let v = as_f64_vec(value, Some(3), "thread 的 axis")?;
                    [v[0], v[1], v[2]]
                }
                None => [0.0, 0.0, 1.0],
            };
            let axis = {
                let len = (axis[0] * axis[0] + axis[1] * axis[1] + axis[2] * axis[2]).sqrt();
                if !len.is_finite() || len <= 1e-12 {
                    return Err(fail("VALUE_RANGE", "thread 的 axis 不能是零向量。", ""));
                }
                [axis[0] / len, axis[1] / len, axis[2] / len]
            };
            let through = as_bool_kw(&args, &["through"], false, "thread 的 through")?;
            let depth = match pick(&args, &["depth", "h"])? {
                Some(value) => Some(positive(value, "thread 的 depth")?),
                None => None,
            };
            if through && depth.is_some() {
                return Err(fail(
                    "DUPLICATE_ARG",
                    "thread 同时给出了 :through true 和 :depth。",
                    "通孔螺纹不需要深度；盲孔螺纹不需要 through。",
                ));
            }
            let depth = if through {
                None
            } else {
                Some(depth.ok_or_else(|| {
                    fail(
                        "ARG_COUNT",
                        "thread 缺少 :depth，或应指定 :through true。",
                        "",
                    )
                })?)
            };
            let tooth = match pick(&args, &["tooth"])? {
                Some(value) => positive(value, "thread 的 tooth")?,
                None => 0.6 * pitch,
            };
            if tooth >= r {
                return Err(fail(
                    "VALUE_RANGE",
                    "thread 的 tooth 必须小于大径半径 :r。",
                    "",
                ));
            }
            let seg = seg_arg(&args, 64, 3, 512)?;
            let inward = [-axis[0], -axis[1], -axis[2]];
            let through_len = if through {
                Some(through_axis_length(kernel, solid, at, inward)?)
            } else {
                None
            };
            let hole_len = match depth {
                Some(depth) => depth,
                None => through_len.unwrap_or(0.0) + 1.0,
            };
            let thread_len = match depth {
                Some(depth) => depth,
                None => through_len.unwrap_or(0.0) + pitch,
            };
            let eps = 1e-3;
            let base = [
                at[0] + axis[0] * eps,
                at[1] + axis[1] * eps,
                at[2] + axis[2] * eps,
            ];
            let euler = z_axis_euler(inward, "thread 的 inward axis")?;
            let hole_cutter = {
                let cylinder = kernel.cylinder_solid(hole_len + eps, r, r, seg, false);
                let rotated = kernel.rotate_solid(&cylinder, euler);
                kernel.translate_solid(&rotated, base)
            };
            let cut = kernel.subtract_solids(&[solid, &hole_cutter]);
            let width = pitch * 0.5;
            let profile = kernel.poly_section(&[vec![
                [eps, -width * 0.5],
                [eps, width * 0.5],
                [eps - tooth, 0.0],
            ]]);
            let x_ref = if inward[0].abs() > 0.9 {
                [0.0, 1.0, 0.0]
            } else {
                [1.0, 0.0, 0.0]
            };
            let ridge = kernel.sweep_helix(&profile, r, pitch, thread_len, inward, at, x_ref)?;
            Ok(Value::Solid(kernel.union_solids(&[&cut, &ridge])))
        }
        "thread-rod" => {
            unknown_kw(
                &args,
                &[
                    "r", "radius", "length", "h", "height", "pitch", "tooth", "at", "axis", "seg",
                ],
                "thread-rod",
            )?;
            if !args.pos.is_empty() {
                return Err(fail(
                    "ARG_COUNT",
                    "thread-rod 不接受位置参数，请使用 :r、:length、:pitch。",
                    "例如 (thread-rod :r 5 :length 20 :pitch 1.5)。",
                ));
            }
            let r = match pick(&args, &["r", "radius"])? {
                Some(value) => positive(value, "thread-rod 的 r")?,
                None => return Err(fail("ARG_COUNT", "thread-rod 缺少大径半径 :r。", "")),
            };
            let length = match pick(&args, &["length", "h", "height"])? {
                Some(value) => positive(value, "thread-rod 的 length")?,
                None => return Err(fail("ARG_COUNT", "thread-rod 缺少长度 :length。", "")),
            };
            let pitch = match pick(&args, &["pitch"])? {
                Some(value) => positive(value, "thread-rod 的 pitch")?,
                None => return Err(fail("ARG_COUNT", "thread-rod 缺少螺距 :pitch。", "")),
            };
            let tooth = match pick(&args, &["tooth"])? {
                Some(value) => positive(value, "thread-rod 的 tooth")?,
                None => 0.6 * pitch,
            };
            if tooth >= r {
                return Err(fail(
                    "VALUE_RANGE",
                    "thread-rod 的 tooth 必须小于大径半径 :r。",
                    "",
                ));
            }
            let at = match pick(&args, &["at"])? {
                Some(value) => {
                    let v = as_f64_vec(value, Some(3), "thread-rod 的 at")?;
                    [v[0], v[1], v[2]]
                }
                None => [0.0, 0.0, 0.0],
            };
            let axis = match pick(&args, &["axis"])? {
                Some(value) => {
                    let v = as_f64_vec(value, Some(3), "thread-rod 的 axis")?;
                    [v[0], v[1], v[2]]
                }
                None => [0.0, 0.0, 1.0],
            };
            let axis = {
                let len = (axis[0] * axis[0] + axis[1] * axis[1] + axis[2] * axis[2]).sqrt();
                if !len.is_finite() || len <= 1e-12 {
                    return Err(fail("VALUE_RANGE", "thread-rod 的 axis 不能是零向量。", ""));
                }
                [axis[0] / len, axis[1] / len, axis[2] / len]
            };
            let seg = seg_arg(&args, 64, 3, 512)?;
            let core_r = r - tooth;
            let euler = z_axis_euler(axis, "thread-rod 的 axis")?;
            let core = {
                let cylinder = kernel.cylinder_solid(length, core_r, core_r, seg, false);
                let rotated = kernel.rotate_solid(&cylinder, euler);
                kernel.translate_solid(&rotated, at)
            };
            let eps = 1e-3;
            let width = pitch * 0.5;
            let profile = kernel.poly_section(&[vec![
                [-eps, -width * 0.5],
                [-eps, width * 0.5],
                [tooth - eps, 0.0],
            ]]);
            let x_ref = if axis[0].abs() > 0.9 {
                [0.0, 1.0, 0.0]
            } else {
                [1.0, 0.0, 0.0]
            };
            let ridge = kernel.sweep_helix(&profile, core_r, pitch, length, axis, at, x_ref)?;
            let raw = kernel.union_solids(&[&core, &ridge]);
            let blank = {
                let cylinder = kernel.cylinder_solid(length, r, r, seg, false);
                let rotated = kernel.rotate_solid(&cylinder, euler);
                kernel.translate_solid(&rotated, at)
            };
            Ok(Value::Solid(kernel.intersect_solids(&[&raw, &blank])))
        }
        "paint" => {
            unknown_kw(&args, &["material", "name"], "paint")?;
            if args.pos.len() != 2 {
                return Err(fail(
                    "ARG_COUNT",
                    "paint 需要颜色和实体两个位置参数。",
                    "例如 (paint \"#4b5563\" (box [20 20 10]))。",
                ));
            }
            let raw = as_string(&args.pos[0], "paint 的颜色")?;
            let Some(color) = normalize_color(raw) else {
                return Err(fail(
                    "INVALID_COLOR",
                    format!("无法识别 paint 颜色 '{raw}'。"),
                    "使用 #RGB/#RRGGBB 或常用颜色名。",
                ));
            };
            let material = match pick(&args, &["material"])? {
                Some(value) => {
                    let name = as_string(value, "paint 的 material")?.to_string();
                    validate_material(&name).map_err(|message| fail("VALUE_RANGE", message, ""))?;
                    Some(name)
                }
                None => None,
            };
            let name = pick(&args, &["name"])?
                .map(|value| as_string(value, "paint 的 name").map(|text| text.to_string()))
                .transpose()?;
            let solid = as_solid(&args.pos[1], "paint 的 solid")?.clone();
            Ok(Value::Painted(Arc::new(ColoredPart {
                geometry: PartGeometry::Solid(solid),
                color,
                material,
                name,
            })))
        }
        "scene" => {
            no_kw(&args, "scene")?;
            if args.pos.is_empty() {
                return Err(fail(
                    "ARG_COUNT",
                    "scene 至少需要一个 (paint 颜色 实体) 分件。",
                    "例如 (scene (paint \"#111\" body) (paint \"#f00\" accent))。",
                ));
            }
            let mut parts = Vec::with_capacity(args.pos.len());
            for (index, value) in args.pos.iter().enumerate() {
                match value {
                    Value::Painted(part) => parts.push((**part).clone()),
                    Value::Scene(scene) => parts.extend(scene.iter().cloned()),
                    other => {
                        return Err(fail(
                            "TYPE_ERROR",
                            format!(
                                "scene 第 {} 个参数必须是 (paint 颜色 实体) 或拆分后的网格场景，得到{}。",
                                index + 1,
                                other.describe()
                            ),
                            "scene 只接受 paint 产生的带颜色实体或 import-glb :split true 生成的场景。",
                        ))
                    }
                }
            }
            Ok(Value::Scene(Arc::new(parts)))
        }
        "edge-ids" | "face-ids" => {
            no_kw(&args, def.name)?;
            if args.pos.len() != 1 {
                return Err(fail(
                    "ARG_COUNT",
                    format!("{} 需要 1 个三维实体。", def.name),
                    "",
                ));
            }
            let solid = as_solid(&args.pos[0], &format!("{} 的 solid", def.name))?;
            let ids = if def.name == "edge-ids" {
                kernel.edge_ids(solid)?
            } else {
                kernel.face_ids(solid)?
            };
            Ok(Value::Vector(
                ids.into_iter().map(|id| Value::Number(id as f64)).collect(),
            ))
        }
        "union" | "subtract" | "intersect" => {
            let min = if def.name == "union" { 1 } else { 2 };
            let geos = geometry_list(&args, def.name, min)?;
            if def.name == "union" && geos.len() == 1 {
                return Ok(geos[0].clone());
            }
            if geo_kind(&geos[0]) == Some("solid") {
                let shapes: Vec<&SolidShape> = geos
                    .iter()
                    .map(|v| match v {
                        Value::Solid(s) => s,
                        _ => unreachable!(),
                    })
                    .collect();
                let result = match def.name {
                    "union" => kernel.union_solids(&shapes),
                    "subtract" => kernel.subtract_solids(&shapes),
                    _ => kernel.intersect_solids(&shapes),
                };
                Ok(Value::Solid(result))
            } else {
                let sections: Vec<&SectionShape> = geos
                    .iter()
                    .map(|v| match v {
                        Value::Section(s) => s,
                        _ => unreachable!(),
                    })
                    .collect();
                let result = match def.name {
                    "union" => kernel.union_sections(&sections),
                    "subtract" => kernel.subtract_sections(&sections),
                    _ => kernel.intersect_sections(&sections),
                };
                Ok(Value::Section(result))
            }
        }
        "move" => {
            let (geo, other) = transform_split(&args, "move")?;
            match geo {
                Value::Solid(m) => {
                    let v = num_vector_arg(other, 3, "move 的位移")?;
                    Ok(Value::Solid(kernel.translate_solid(m, [v[0], v[1], v[2]])))
                }
                Value::Section(s) => {
                    let v = num_vector_arg(other, 2, "move 的二维位移")?;
                    Ok(Value::Section(kernel.translate_section(s, [v[0], v[1]])))
                }
                _ => unreachable!(),
            }
        }
        "rotate" => {
            let (geo, other) = transform_split(&args, "rotate")?;
            match geo {
                Value::Solid(m) => {
                    let angles = match other {
                        Value::Number(n) => vec![0.0, 0.0, *n],
                        _ => num_vector_arg(other, 3, "rotate 的角度")?,
                    };
                    Ok(Value::Solid(
                        kernel.rotate_solid(m, [angles[0], angles[1], angles[2]]),
                    ))
                }
                Value::Section(s) => {
                    let angle = match other {
                        Value::Number(n) => *n,
                        Value::Vector(items) if items.len() == 1 => {
                            as_number(&items[0], "rotate 的角度")?
                        }
                        _ => {
                            return Err(fail(
                                "TYPE_ERROR",
                                "截面的 rotate 需要一个角度数字（绕 Z 轴）。",
                                "例如 (rotate 45 (square [10 10]))。",
                            ))
                        }
                    };
                    Ok(Value::Section(kernel.rotate_section(s, angle)))
                }
                _ => unreachable!(),
            }
        }
        "scale" => {
            let (geo, other) = transform_split(&args, "scale")?;
            match geo {
                Value::Solid(m) => {
                    let v = num_vec_or_number(other, 3, "scale 的比例")?;
                    Ok(Value::Solid(kernel.scale_solid(m, [v[0], v[1], v[2]])))
                }
                Value::Section(s) => {
                    let v = num_vec_or_number(other, 2, "scale 的比例")?;
                    Ok(Value::Section(kernel.scale_section(s, [v[0], v[1]])))
                }
                _ => unreachable!(),
            }
        }
        "mirror" => {
            let (geo, other) = transform_split(&args, "mirror")?;
            match geo {
                Value::Solid(m) => {
                    let v = num_vector_arg(other, 3, "mirror 的法线")?;
                    Ok(Value::Solid(kernel.mirror_solid(m, [v[0], v[1], v[2]])))
                }
                Value::Section(s) => {
                    let v = num_vector_arg(other, 2, "mirror 的法线")?;
                    Ok(Value::Section(kernel.mirror_section(s, [v[0], v[1]])))
                }
                _ => unreachable!(),
            }
        }
        "mate" => {
            unknown_kw(
                &args,
                &["from", "axis", "to", "to-axis", "roll", "flip"],
                "mate",
            )?;
            if args.pos.len() != 1 {
                return Err(fail(
                    "ARG_COUNT",
                    "mate 需要 1 个实体作为位置参数。",
                    "例如 (mate part :from [0 0 0] :axis [0 0 1] :to [10 0 0] :to-axis [1 0 0])。",
                ));
            }
            let solid = as_solid(&args.pos[0], "mate 的 solid")?;
            let from = match pick(&args, &["from"])? {
                Some(value) => vec3_value(value, "mate 的 from")?,
                None => {
                    return Err(fail(
                        "ARG_COUNT",
                        "mate 缺少源点 :from。",
                        "例如 :from [0 0 0]。",
                    ))
                }
            };
            let to = match pick(&args, &["to"])? {
                Some(value) => vec3_value(value, "mate 的 to")?,
                None => {
                    return Err(fail(
                        "ARG_COUNT",
                        "mate 缺少目标点 :to。",
                        "例如 :to [10 0 0]。",
                    ))
                }
            };
            let axis = match pick(&args, &["axis"])? {
                Some(value) => unit_axis(value, "mate 的 axis")?,
                None => DVec3::Z,
            };
            let to_axis = match pick(&args, &["to-axis"])? {
                Some(value) => unit_axis(value, "mate 的 to-axis")?,
                None => DVec3::Z,
            };
            let roll = match pick(&args, &["roll"])? {
                Some(value) => as_number(value, "mate 的 roll")?,
                None => 0.0,
            };
            let flip = as_bool_kw(&args, &["flip"], false, "mate 的 flip")?;
            let (angles, translation) = mate_motion(from, axis, to, to_axis, roll, flip);
            let rotated = kernel.rotate_solid(solid, angles);
            let moved = kernel.translate_solid(&rotated, translation);
            Ok(Value::Solid(moved))
        }
        "pattern" => {
            unknown_kw(&args, &["count", "step"], "pattern")?;
            if args.pos.is_empty() {
                return Err(fail("ARG_COUNT", "pattern 需要几何体作为参数。", ""));
            }
            if args.pos.len() > 3 {
                return Err(fail(
                    "ARG_COUNT",
                    "pattern 最多接受 3 个位置参数：geometry、count、step。",
                    "",
                ));
            }
            let geo = &args.pos[0];
            if geo_kind(geo).is_none() {
                return Err(type_error("pattern 的 geometry", geo, "几何体"));
            }
            let mut count = args.pos.get(1).cloned();
            let mut step = args.pos.get(2).cloned();
            if let Some(v) = pick(&args, &["count"])? {
                if count.is_some() {
                    return Err(fail(
                        "DUPLICATE_ARG",
                        "pattern 同时给出了位置 count 和 :count。",
                        "",
                    ));
                }
                count = Some(v.clone());
            }
            if let Some(v) = pick(&args, &["step"])? {
                if step.is_some() {
                    return Err(fail(
                        "DUPLICATE_ARG",
                        "pattern 同时给出了位置 step 和 :step。",
                        "",
                    ));
                }
                step = Some(v.clone());
            }
            let count = match count {
                Some(v) => as_int(&v, "pattern 的 count", 1, 200)? as usize,
                None => 2,
            };
            match geo {
                Value::Solid(shape) => {
                    let s = match step {
                        Some(v) => num_vector_arg(&v, 3, "pattern 的 step")?,
                        None => vec![10.0, 0.0, 0.0],
                    };
                    if count == 1 {
                        return Ok(Value::Solid(shape.clone()));
                    }
                    let copies: Vec<SolidShape> = (0..count)
                        .map(|i| {
                            let f = i as f64;
                            kernel.translate_solid(shape, [s[0] * f, s[1] * f, s[2] * f])
                        })
                        .collect();
                    let refs: Vec<&SolidShape> = copies.iter().collect();
                    Ok(Value::Solid(kernel.union_solids(&refs)))
                }
                Value::Section(shape) => {
                    let s = match step {
                        Some(v) => num_vector_arg(&v, 2, "pattern 的 step")?,
                        None => vec![10.0, 0.0],
                    };
                    if count == 1 {
                        return Ok(Value::Section(shape.clone()));
                    }
                    let copies: Vec<SectionShape> = (0..count)
                        .map(|i| {
                            let f = i as f64;
                            kernel.translate_section(shape, [s[0] * f, s[1] * f])
                        })
                        .collect();
                    let refs: Vec<&SectionShape> = copies.iter().collect();
                    Ok(Value::Section(kernel.union_sections(&refs)))
                }
                _ => unreachable!(),
            }
        }
        "ring" => {
            unknown_kw(&args, &["count", "radius", "angle"], "ring")?;
            if args.pos.len() != 1 {
                return Err(fail(
                    "ARG_COUNT",
                    "ring 只接受 1 个位置参数（几何体），其余用关键字。",
                    "",
                ));
            }
            let geo = &args.pos[0];
            if geo_kind(geo).is_none() {
                return Err(type_error("ring 的 geometry", geo, "几何体"));
            }
            let count = match pick(&args, &["count"])? {
                Some(v) => as_int(v, "ring 的 count", 1, 200)? as usize,
                None => 6,
            };
            let radius = match pick(&args, &["radius"])? {
                Some(v) => nonneg(v, "ring 的 radius")?,
                None => 20.0,
            };
            let total = match pick(&args, &["angle"])? {
                Some(v) => as_number(v, "ring 的 angle")?,
                None => 360.0,
            };
            let degs: Vec<f64> = (0..count)
                .map(|i| total * (i as f64) / (count as f64))
                .collect();
            match geo {
                Value::Solid(shape) => {
                    if count == 1 {
                        return Ok(Value::Solid(
                            kernel.translate_solid(shape, [radius, 0.0, 0.0]),
                        ));
                    }
                    let copies: Vec<SolidShape> = degs
                        .iter()
                        .map(|deg| {
                            let shifted = kernel.translate_solid(shape, [radius, 0.0, 0.0]);
                            kernel.rotate_solid(&shifted, [0.0, 0.0, *deg])
                        })
                        .collect();
                    let refs: Vec<&SolidShape> = copies.iter().collect();
                    Ok(Value::Solid(kernel.union_solids(&refs)))
                }
                Value::Section(shape) => {
                    if count == 1 {
                        return Ok(Value::Section(
                            kernel.translate_section(shape, [radius, 0.0]),
                        ));
                    }
                    let copies: Vec<SectionShape> = degs
                        .iter()
                        .map(|deg| {
                            let shifted = kernel.translate_section(shape, [radius, 0.0]);
                            kernel.rotate_section(&shifted, *deg)
                        })
                        .collect();
                    let refs: Vec<&SectionShape> = copies.iter().collect();
                    Ok(Value::Section(kernel.union_sections(&refs)))
                }
                _ => unreachable!(),
            }
        }
        "hull" => {
            let geos = geometry_list(&args, "hull", 1)?;
            if geo_kind(&geos[0]) == Some("solid") {
                let shapes: Vec<&SolidShape> = geos
                    .iter()
                    .map(|v| match v {
                        Value::Solid(s) => s,
                        _ => unreachable!(),
                    })
                    .collect();
                Ok(Value::Solid(kernel.hull_solids(&shapes)))
            } else {
                let sections: Vec<&SectionShape> = geos
                    .iter()
                    .map(|v| match v {
                        Value::Section(s) => s,
                        _ => unreachable!(),
                    })
                    .collect();
                Ok(Value::Section(kernel.hull_sections(&sections)))
            }
        }
        "slice" => {
            unknown_kw(&args, &["z"], "slice")?;
            if args.pos.is_empty() {
                return Err(fail("ARG_COUNT", "slice 需要三维实体。", ""));
            }
            if args.pos.len() > 2 {
                return Err(fail(
                    "ARG_COUNT",
                    "slice 最多接受 2 个位置参数：solid、z。",
                    "",
                ));
            }
            let solid = as_solid(&args.pos[0], "slice 的 solid")?;
            let mut z = args.pos.get(1).cloned();
            if let Some(v) = pick(&args, &["z"])? {
                if z.is_some() {
                    return Err(fail(
                        "DUPLICATE_ARG",
                        "slice 同时给出了位置 z 和关键字 :z。",
                        "",
                    ));
                }
                z = Some(v.clone());
            }
            let z = match z {
                Some(v) => as_number(&v, "slice 的 z")?,
                None => 0.0,
            };
            Ok(Value::Section(kernel.slice(solid, z)))
        }
        "project" => {
            no_kw(&args, "project")?;
            if args.pos.len() != 1 {
                return Err(fail("ARG_COUNT", "project 需要 1 个三维实体。", ""));
            }
            let solid = as_solid(&args.pos[0], "project 的 solid")?;
            Ok(Value::Section(kernel.project(solid)))
        }
        "fillet" => {
            unknown_kw(
                &args,
                &[
                    "r",
                    "radius",
                    "seg",
                    "edge-axis",
                    "face-normal",
                    "edge-point",
                    "face-point",
                    "edge-id",
                    "face-id",
                    "edge-index",
                    "face-index",
                    "edge-name",
                    "face-name",
                ],
                "fillet",
            )?;
            if args.pos.is_empty() {
                return Err(fail("ARG_COUNT", "fillet 需要几何体。", ""));
            }
            if args.pos.len() > 2 {
                return Err(fail(
                    "ARG_COUNT",
                    "fillet 最多接受 2 个位置参数：geometry、r。",
                    "",
                ));
            }
            let geo = &args.pos[0];
            let mut r = args.pos.get(1).cloned();
            if let Some(v) = pick(&args, &["r", "radius"])? {
                if r.is_some() {
                    return Err(fail(
                        "DUPLICATE_ARG",
                        "fillet 同时给出了位置参数和关键字 :r。",
                        "",
                    ));
                }
                r = Some(v.clone());
            }
            let Some(r) = r else {
                return Err(fail("ARG_COUNT", "fillet 需要通过 :r 指定圆角半径。", ""));
            };
            let r = positive(&r, "fillet 的 r")?;
            let seg = seg_arg(&args, 24, 8, 256)?;
            let selection = selection_arg(&args, "fillet")?;
            match geo {
                Value::Solid(shape) => Ok(Value::Solid(
                    kernel.fillet_solid_selected(shape, r, seg, &selection)?,
                )),
                Value::Section(shape) => {
                    if !matches!(selection, EdgeSelection::All) {
                        return Err(fail(
                            "ARG_CONFLICT",
                            "fillet 的边/面选择器只适用于实体，不适用于二维截面。",
                            "二维截面的 fillet 只能省略选择器。",
                        ));
                    }
                    Ok(Value::Section(kernel.fillet_section(shape, r, seg)?))
                }
                _ => Err(type_error("fillet 的 geometry", geo, "几何体")),
            }
        }
        "chamfer" => {
            unknown_kw(
                &args,
                &[
                    "c",
                    "size",
                    "seg",
                    "edge-axis",
                    "face-normal",
                    "edge-point",
                    "face-point",
                    "edge-id",
                    "face-id",
                    "edge-index",
                    "face-index",
                    "edge-name",
                    "face-name",
                ],
                "chamfer",
            )?;
            if args.pos.is_empty() {
                return Err(fail("ARG_COUNT", "chamfer 需要几何体。", ""));
            }
            if args.pos.len() > 2 {
                return Err(fail(
                    "ARG_COUNT",
                    "chamfer 最多接受 2 个位置参数：geometry、c。",
                    "",
                ));
            }
            let geo = &args.pos[0];
            let mut c = args.pos.get(1).cloned();
            if let Some(v) = pick(&args, &["c", "size"])? {
                if c.is_some() {
                    return Err(fail(
                        "DUPLICATE_ARG",
                        "chamfer 同时给出了位置参数和 :c。",
                        "",
                    ));
                }
                c = Some(v.clone());
            }
            let Some(c) = c else {
                return Err(fail("ARG_COUNT", "chamfer 需要通过 :c 指定倒角尺寸。", ""));
            };
            let c = positive(&c, "chamfer 的 c")?;
            let seg = seg_arg(&args, 24, 8, 256)?;
            let selection = selection_arg(&args, "chamfer")?;
            match geo {
                Value::Solid(shape) => Ok(Value::Solid(
                    kernel.chamfer_solid_selected(shape, c, seg, &selection)?,
                )),
                Value::Section(shape) => {
                    if !matches!(selection, EdgeSelection::All) {
                        return Err(fail(
                            "ARG_CONFLICT",
                            "chamfer 的边/面选择器只适用于实体，不适用于二维截面。",
                            "二维截面的 chamfer 只能省略选择器。",
                        ));
                    }
                    Ok(Value::Section(kernel.chamfer_section(shape, c, seg)?))
                }
                _ => Err(type_error("chamfer 的 geometry", geo, "几何体")),
            }
        }
        "shell" => {
            unknown_kw(&args, &["t", "thickness", "seg"], "shell")?;
            if args.pos.is_empty() {
                return Err(fail("ARG_COUNT", "shell 需要三维实体。", ""));
            }
            if args.pos.len() > 2 {
                return Err(fail(
                    "ARG_COUNT",
                    "shell 最多接受 2 个位置参数：solid、t。",
                    "",
                ));
            }
            let solid = as_solid(&args.pos[0], "shell 的 solid")?;
            let mut t = args.pos.get(1).cloned();
            if let Some(v) = pick(&args, &["t", "thickness"])? {
                if t.is_some() {
                    return Err(fail("DUPLICATE_ARG", "shell 同时给出了位置参数和 :t。", ""));
                }
                t = Some(v.clone());
            }
            let Some(t) = t else {
                return Err(fail("ARG_COUNT", "shell 需要通过 :t 指定壁厚。", ""));
            };
            let t = positive(&t, "shell 的 t")?;
            let seg = seg_arg(&args, 24, 8, 256)?;
            Ok(Value::Solid(kernel.shell_solid(solid, t, seg)?))
        }
        "offset" => {
            unknown_kw(&args, &["d", "delta", "join", "seg", "miter"], "offset")?;
            if args.pos.is_empty() {
                return Err(fail("ARG_COUNT", "offset 需要二维截面。", ""));
            }
            if args.pos.len() > 2 {
                return Err(fail(
                    "ARG_COUNT",
                    "offset 最多接受 2 个位置参数：section、d。",
                    "",
                ));
            }
            let section = as_section(&args.pos[0], "offset 的 section")?;
            let mut d = args.pos.get(1).cloned();
            if let Some(v) = pick(&args, &["d", "delta"])? {
                if d.is_some() {
                    return Err(fail(
                        "DUPLICATE_ARG",
                        "offset 同时给出了位置参数和 :d。",
                        "",
                    ));
                }
                d = Some(v.clone());
            }
            let Some(d) = d else {
                return Err(fail("ARG_COUNT", "offset 需要通过 :d 指定偏移量。", ""));
            };
            let d = as_number(&d, "offset 的 d")?;
            let join = match pick(&args, &["join"])? {
                Some(v) => join_type(as_string(v, "offset 的 join")?)?,
                None => JoinKind::Round,
            };
            let seg = seg_arg(&args, 32, 3, 512)?;
            let miter = match pick(&args, &["miter"])? {
                Some(v) => {
                    let m = as_number(v, "offset 的 miter")?;
                    if m < 2.0 {
                        return Err(fail("VALUE_RANGE", "offset 的 miter 不能小于 2。", ""));
                    }
                    m
                }
                None => 2.0,
            };
            Ok(Value::Section(
                kernel.offset_section(section, d, join, miter, seg)?,
            ))
        }
        "+" => arithmetic_add(&args),
        "-" => arithmetic_sub(&args),
        "*" => arithmetic_mul(&args),
        "/" => arithmetic_div(&args),
        "^" | "pow" => binary(&args, "^", |a, b| a.powf(b)),
        "%" => {
            let nums = no_kw_numbers(&args, "%", 2)?;
            if nums.len() != 2 {
                return Err(fail("ARG_COUNT", "% 需要 2 个数字参数。", ""));
            }
            if nums[1] == 0.0 {
                return Err(fail(
                    "DIVISION_BY_ZERO",
                    "除数不能为 0。",
                    "检查分母表达式。",
                ));
            }
            Ok(Value::Number(nums[0] % nums[1]))
        }
        "min" | "max" => {
            let nums = no_kw_numbers(&args, def.name, 1)?;
            let result = if def.name == "min" {
                nums.iter().copied().fold(f64::INFINITY, f64::min)
            } else {
                nums.iter().copied().fold(f64::NEG_INFINITY, f64::max)
            };
            Ok(Value::Number(result))
        }
        "abs" => unary(&args, "abs", f64::abs),
        "sqrt" => {
            let nums = no_kw_numbers(&args, "sqrt", 1)?;
            if nums.len() != 1 {
                return Err(fail("ARG_COUNT", "sqrt 需要 1 个数字参数。", ""));
            }
            if nums[0] < 0.0 {
                return Err(fail(
                    "VALUE_RANGE",
                    "sqrt 的参数不能为负数。",
                    "检查尺寸表达式是否算出了负数。",
                ));
            }
            Ok(Value::Number(nums[0].sqrt()))
        }
        "floor" => unary(&args, "floor", f64::floor),
        "ceil" => unary(&args, "ceil", f64::ceil),
        "round" => unary(&args, "round", f64::round),
        "sign" => unary(&args, "sign", |x| {
            if x > 0.0 {
                1.0
            } else if x < 0.0 {
                -1.0
            } else {
                0.0
            }
        }),
        "sin" => unary(&args, "sin", |d| d.to_radians().sin()),
        "cos" => unary(&args, "cos", |d| d.to_radians().cos()),
        "tan" => unary(&args, "tan", |d| d.to_radians().tan()),
        "asin" => {
            let nums = no_kw_numbers(&args, "asin", 1)?;
            if nums.len() != 1 {
                return Err(fail("ARG_COUNT", "asin 需要 1 个数字参数。", ""));
            }
            if !(-1.0..=1.0).contains(&nums[0]) {
                return Err(fail("VALUE_RANGE", "asin 的参数必须在 [-1, 1] 内。", ""));
            }
            Ok(Value::Number(nums[0].asin().to_degrees()))
        }
        "acos" => {
            let nums = no_kw_numbers(&args, "acos", 1)?;
            if nums.len() != 1 {
                return Err(fail("ARG_COUNT", "acos 需要 1 个数字参数。", ""));
            }
            if !(-1.0..=1.0).contains(&nums[0]) {
                return Err(fail("VALUE_RANGE", "acos 的参数必须在 [-1, 1] 内。", ""));
            }
            Ok(Value::Number(nums[0].acos().to_degrees()))
        }
        "atan" => unary(&args, "atan", |x| x.atan().to_degrees()),
        "atan2" => {
            let nums = no_kw_numbers(&args, "atan2", 2)?;
            if nums.len() != 2 {
                return Err(fail("ARG_COUNT", "atan2 需要 2 个数字参数。", ""));
            }
            Ok(Value::Number(nums[0].atan2(nums[1]).to_degrees()))
        }
        "clamp" => {
            let nums = no_kw_numbers(&args, "clamp", 3)?;
            if nums.len() != 3 {
                return Err(fail(
                    "ARG_COUNT",
                    "clamp 需要 3 个数字参数：x、lo、hi。",
                    "",
                ));
            }
            Ok(Value::Number(nums[0].clamp(nums[1], nums[2])))
        }
        "lerp" => {
            let nums = no_kw_numbers(&args, "lerp", 3)?;
            if nums.len() != 3 {
                return Err(fail("ARG_COUNT", "lerp 需要 3 个数字参数。", ""));
            }
            Ok(Value::Number(nums[0] + (nums[1] - nums[0]) * nums[2]))
        }
        "hypot" => {
            let nums = no_kw_numbers(&args, "hypot", 1)?;
            Ok(Value::Number(
                nums.iter().map(|v| v * v).sum::<f64>().sqrt(),
            ))
        }
        "dot" => {
            no_kw(&args, "dot")?;
            if args.pos.len() != 2 {
                return Err(fail("ARG_COUNT", "dot 需要 2 个向量。", ""));
            }
            let a = vector_numeric(&args.pos[0], "dot 的第一个向量")?;
            let b = vector_numeric(&args.pos[1], "dot 的第二个向量")?;
            if a.len() != b.len() {
                return Err(fail("TYPE_ERROR", "dot 的两个向量维度不同。", ""));
            }
            Ok(Value::Number(
                a.iter().zip(b.iter()).map(|(x, y)| x * y).sum(),
            ))
        }
        "cross" => {
            no_kw(&args, "cross")?;
            if args.pos.len() != 2 {
                return Err(fail("ARG_COUNT", "cross 需要 2 个三维向量。", ""));
            }
            let a = num_vector_arg(&args.pos[0], 3, "cross 的第一个向量")?;
            let b = num_vector_arg(&args.pos[1], 3, "cross 的第二个向量")?;
            Ok(Value::Vector(vec![
                Value::Number(a[1] * b[2] - a[2] * b[1]),
                Value::Number(a[2] * b[0] - a[0] * b[2]),
                Value::Number(a[0] * b[1] - a[1] * b[0]),
            ]))
        }
        "==" => {
            no_kw(&args, "==")?;
            if args.pos.len() != 2 {
                return Err(fail("ARG_COUNT", "== 需要 2 个参数。", ""));
            }
            Ok(Value::Bool(deep_equal(&args.pos[0], &args.pos[1])?))
        }
        "!=" => {
            no_kw(&args, "!=")?;
            if args.pos.len() != 2 {
                return Err(fail("ARG_COUNT", "!= 需要 2 个参数。", ""));
            }
            Ok(Value::Bool(!deep_equal(&args.pos[0], &args.pos[1])?))
        }
        ">" => compare_numbers(&args, ">", |a, b| a > b),
        ">=" => compare_numbers(&args, ">=", |a, b| a >= b),
        "<" => compare_numbers(&args, "<", |a, b| a < b),
        "<=" => compare_numbers(&args, "<=", |a, b| a <= b),
        _ => Err(fail(
            "UNKNOWN_OPERATION",
            format!("未实现的几何操作 '{}'。", def.name),
            "这是引擎自身的缺陷，请提交 issue。",
        )),
    }
}
