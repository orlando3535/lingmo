//! Vector engineering-drawing export.
//!
//! Three orthographic views are obtained through the kernel's HLR projection:
//! a top view, a front view and a right view. The visible outline curves are
//! discretized into SVG polylines; dimensions come from the projected bounding
//! boxes and parameter tolerances are listed as metadata. A mid-height Z section
//! (cutaway) is added when the kernel can cut and project the model.

use std::fmt::Write as _;

use crate::kernel::{Kernel, SolidShape};
use crate::value::{ParamRecord, Value};

const SHEET_WIDTH: f64 = 420.0;
const SHEET_HEIGHT: f64 = 297.0;
const VIEW_MAX_WIDTH: f64 = 110.0;
const VIEW_MAX_HEIGHT: f64 = 55.0;

struct View {
    label: &'static str,
    paths: Vec<Vec<[f64; 2]>>,
    hidden: Vec<Vec<[f64; 2]>>,
    min: [f64; 2],
    max: [f64; 2],
    /// Exact overall extents of the rotated solid in the view plane.
    dims: [f64; 2],
}

impl View {
    fn width(&self) -> f64 {
        self.max[0] - self.min[0]
    }

    fn height(&self) -> f64 {
        self.max[1] - self.min[1]
    }
}

fn view(
    kernel: &dyn Kernel,
    solid: &SolidShape,
    label: &'static str,
    rotation: [f64; 3],
) -> Result<View, String> {
    let rotated = kernel.rotate_solid(solid, rotation);
    let bounds = kernel
        .solid_bounding_box(&rotated)
        .ok_or_else(|| format!("{label} 视图无法计算包围盒。"))?;
    let dims = [bounds.1[0] - bounds.0[0], bounds.1[1] - bounds.0[1]];
    let visible = kernel
        .view_paths(&rotated)
        .map_err(|error| format!("{label} 视图无法提取可见轮廓：{}", error.message))?;
    let hidden = kernel
        .hidden_view_paths(&rotated)
        .map_err(|error| format!("{label} 视图无法提取隐藏线：{}", error.message))?;
    let mut min = [f64::INFINITY; 2];
    let mut max = [f64::NEG_INFINITY; 2];
    for path in visible.iter().chain(hidden.iter()) {
        for point in path {
            if !point[0].is_finite() || !point[1].is_finite() {
                continue;
            }
            min[0] = min[0].min(point[0]);
            min[1] = min[1].min(point[1]);
            max[0] = max[0].max(point[0]);
            max[1] = max[1].max(point[1]);
        }
    }
    if !min[0].is_finite() || !min[1].is_finite() {
        return Err(format!("{label} 视图为空。"));
    }
    Ok(View {
        label,
        paths: visible,
        hidden,
        min,
        max,
        dims,
    })
}

fn xml_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

fn fmt_number(value: f64) -> String {
    format!("{value:.2}")
}

fn path_data(paths: &[Vec<[f64; 2]>], view: &View, center: [f64; 2], scale: f64) -> String {
    let mut out = String::new();
    for path in paths {
        let mut first = true;
        for point in path {
            let x = center[0] + (point[0] - view.min[0] - view.width() / 2.0) * scale;
            let y = center[1] - (point[1] - view.min[1] - view.height() / 2.0) * scale;
            if first {
                let _ = write!(out, "M {x:.3} {y:.3}");
                first = false;
            } else {
                let _ = write!(out, " L {x:.3} {y:.3}");
            }
        }
    }
    out
}

fn horizontal_dimension(out: &mut String, x1: f64, x2: f64, y_view: f64, y_dim: f64, label: &str) {
    let _ = writeln!(
        out,
        "<line class=\"dim\" x1=\"{x1:.3}\" y1=\"{y_view:.3}\" x2=\"{x1:.3}\" y2=\"{dim_end:.3}\"/>",
        dim_end = y_dim + 1.5
    );
    let _ = writeln!(
        out,
        "<line class=\"dim\" x1=\"{x2:.3}\" y1=\"{y_view:.3}\" x2=\"{x2:.3}\" y2=\"{dim_end:.3}\"/>",
        dim_end = y_dim + 1.5
    );
    let _ = writeln!(
        out,
        "<line class=\"dim\" x1=\"{x1:.3}\" y1=\"{y_dim:.3}\" x2=\"{x2:.3}\" y2=\"{y_dim:.3}\"/>"
    );
    let _ = writeln!(
        out,
        "<path class=\"dim\" d=\"M {x1:.3} {y_dim:.3} l 1.8 -0.8 M {x1:.3} {y_dim:.3} l 1.8 0.8 M {x2:.3} {y_dim:.3} l -1.8 -0.8 M {x2:.3} {y_dim:.3} l -1.8 0.8\"/>"
    );
    let _ = writeln!(
        out,
        "<text class=\"dim-text\" x=\"{:.3}\" y=\"{:.3}\" text-anchor=\"middle\">{}</text>",
        (x1 + x2) / 2.0,
        y_dim + 3.2,
        xml_escape(label)
    );
}

fn vertical_dimension(out: &mut String, x_view: f64, y1: f64, y2: f64, x_dim: f64, label: &str) {
    let _ = writeln!(
        out,
        "<line class=\"dim\" x1=\"{x_view:.3}\" y1=\"{y1:.3}\" x2=\"{dim_end:.3}\" y2=\"{y1:.3}\"/>",
        dim_end = x_dim + 1.5
    );
    let _ = writeln!(
        out,
        "<line class=\"dim\" x1=\"{x_view:.3}\" y1=\"{y2:.3}\" x2=\"{dim_end:.3}\" y2=\"{y2:.3}\"/>",
        dim_end = x_dim + 1.5
    );
    let _ = writeln!(
        out,
        "<line class=\"dim\" x1=\"{x_dim:.3}\" y1=\"{y1:.3}\" x2=\"{x_dim:.3}\" y2=\"{y2:.3}\"/>"
    );
    let _ = writeln!(
        out,
        "<path class=\"dim\" d=\"M {x_dim:.3} {y1:.3} l -0.8 1.8 M {x_dim:.3} {y1:.3} l 0.8 1.8 M {x_dim:.3} {y2:.3} l -0.8 -1.8 M {x_dim:.3} {y2:.3} l 0.8 -1.8\"/>"
    );
    let mid = (y1 + y2) / 2.0;
    let _ = writeln!(
        out,
        "<text class=\"dim-text\" x=\"{:.3}\" y=\"{:.3}\" text-anchor=\"middle\" transform=\"rotate(-90 {:.3} {:.3})\">{}</text>",
        x_dim + 3.2,
        mid,
        x_dim + 3.2,
        mid,
        xml_escape(label)
    );
}

fn section_view(kernel: &dyn Kernel, solid: &SolidShape) -> Option<View> {
    let (min, max) = kernel.solid_bounding_box(solid)?;
    let dx = max[0] - min[0];
    let dy = max[1] - min[1];
    let dz = max[2] - min[2];
    if dx <= 0.0 || dy <= 0.0 || dz <= 0.0 {
        return None;
    }
    let mid_z = (min[2] + max[2]) * 0.5;
    let margin = (dx * dx + dy * dy + dz * dz).sqrt() * 0.1 + 1.0;
    let cutter = kernel.cube_solid(
        [dx + 2.0 * margin, dy + 2.0 * margin, dz + 2.0 * margin],
        false,
    );
    let cutter = kernel.translate_solid(&cutter, [min[0] - margin, min[1] - margin, mid_z]);
    let cut = kernel.subtract_solids(&[solid, &cutter]);
    view(kernel, &cut, "SECTION A-A", [0.0, 0.0, 0.0]).ok()
}

/// Render an A4 landscape engineering drawing as SVG.
///
/// Views are top, front and right (third-angle layout). Only visible HLR
/// outlines are drawn. Curves are discretized by the kernel path export;
/// dimensions are the projected overall extents in millimetres.
pub fn drawing_svg(
    kernel: &dyn Kernel,
    solid: &SolidShape,
    name: &str,
    params: &[ParamRecord],
) -> Result<String, String> {
    let top = view(kernel, solid, "TOP", [0.0, 0.0, 0.0])?;
    let front = view(kernel, solid, "FRONT", [-90.0, 0.0, 0.0])?;
    let right = view(kernel, solid, "RIGHT", [0.0, -90.0, -90.0])?;
    let section = section_view(kernel, solid);
    let views: Vec<&View> = [Some(&top), Some(&front), Some(&right), section.as_ref()]
        .into_iter()
        .flatten()
        .collect();
    let has_hidden = views.iter().any(|view| !view.hidden.is_empty());
    let max_width = views
        .iter()
        .map(|view| view.dims[0])
        .fold(0.0, f64::max)
        .max(1e-9);
    let max_height = views
        .iter()
        .map(|view| view.dims[1])
        .fold(0.0, f64::max)
        .max(1e-9);
    let scale = (VIEW_MAX_WIDTH / max_width)
        .min(VIEW_MAX_HEIGHT / max_height)
        .min(2.0);
    if !scale.is_finite() || scale <= 0.0 {
        return Err("工程图比例无效。".to_string());
    }

    let model_name = xml_escape(name);
    let mut out = String::new();
    let _ = writeln!(
        out,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{SHEET_WIDTH}mm\" height=\"{SHEET_HEIGHT}mm\" viewBox=\"0 0 {SHEET_WIDTH} {SHEET_HEIGHT}\">"
    );
    let _ = writeln!(
        out,
        "<style>\
         .outline{{fill:none;stroke:#111827;stroke-width:0.35;stroke-linecap:round;stroke-linejoin:round}}\
         .hidden{{fill:none;stroke:#6b7280;stroke-width:0.18;stroke-dasharray:2.4 1.4;stroke-linecap:round;stroke-linejoin:round}}\
         .dim{{fill:none;stroke:#4b5563;stroke-width:0.16}}\
         .text{{fill:#111827;font-family:'Segoe UI','Noto Sans SC',sans-serif;font-size:3px}}\
         .small{{fill:#374151;font-family:'Segoe UI','Noto Sans SC',sans-serif;font-size:2.25px}}\
         .dim-text{{fill:#111827;font-family:'Segoe UI','Noto Sans SC',sans-serif;font-size:2.5px}}\
         .view-label{{fill:#111827;font-family:'Segoe UI','Noto Sans SC',sans-serif;font-size:3.2px;font-weight:700}}\
         .border{{fill:none;stroke:#111827;stroke-width:0.45}}\
         .title{{fill:#111827;font-family:'Segoe UI','Noto Sans SC',sans-serif;font-size:4.2px;font-weight:700}}\
         </style>"
    );
    let _ = writeln!(
        out,
        "<rect class=\"border\" x=\"8\" y=\"8\" width=\"404\" height=\"281\"/>"
    );
    let outline_note = if has_hidden {
        "VISIBLE + HIDDEN HLR OUTLINES"
    } else {
        "VISIBLE HLR OUTLINES"
    };
    let section_note = if section.is_some() {
        " · SECTION A-A: MID-Z CUT (UNHATCHED)"
    } else {
        ""
    };
    let _ = writeln!(
        out,
        "<text class=\"small\" x=\"12\" y=\"15\">LINGMO ENGINEERING DRAWING · {outline_note} · CURVES DISCRETIZED · UNITS mm</text>"
    );

    let mut placements = vec![
        (&top, [130.0, 80.0]),
        (&front, [130.0, 190.0]),
        (&right, [300.0, 190.0]),
    ];
    if let Some(section) = section.as_ref() {
        placements.push((section, [300.0, 80.0]));
    }
    for (view, center) in placements {
        let half_w = view.dims[0] * scale / 2.0;
        let half_h = view.dims[1] * scale / 2.0;
        let left = center[0] - half_w;
        let right_x = center[0] + half_w;
        let top_y = center[1] - half_h;
        let bottom_y = center[1] + half_h;
        if !view.hidden.is_empty() {
            let _ = writeln!(
                out,
                "<path class=\"hidden\" d=\"{}\"/>",
                path_data(&view.hidden, view, center, scale)
            );
        }
        let _ = writeln!(
            out,
            "<path class=\"outline\" d=\"{}\"/>",
            path_data(&view.paths, view, center, scale)
        );
        let _ = writeln!(
            out,
            "<text class=\"view-label\" x=\"{:.3}\" y=\"{:.3}\" text-anchor=\"middle\">{}</text>",
            center[0],
            top_y - 4.0,
            view.label
        );
        horizontal_dimension(
            &mut out,
            left,
            right_x,
            bottom_y,
            bottom_y + 7.0,
            &fmt_number(view.dims[0]),
        );
        vertical_dimension(
            &mut out,
            right_x,
            top_y,
            bottom_y,
            right_x + 7.0,
            &fmt_number(view.dims[1]),
        );
    }

    let _ = writeln!(
        out,
        "<rect class=\"border\" x=\"270\" y=\"250\" width=\"142\" height=\"35\"/>"
    );
    let _ = writeln!(
        out,
        "<line class=\"dim\" x1=\"270\" y1=\"258\" x2=\"412\" y2=\"258\"/>"
    );
    let _ = writeln!(
        out,
        "<text class=\"title\" x=\"274\" y=\"255\">LingMo 灵模</text>"
    );
    let _ = writeln!(
        out,
        "<text class=\"text\" x=\"274\" y=\"264\">MODEL: {}</text>",
        model_name
    );
    let _ = writeln!(
        out,
        "<text class=\"small\" x=\"274\" y=\"269\">UNITS: mm · THIRD-ANGLE PROJECTION</text>"
    );
    let _ = writeln!(
        out,
        "<text class=\"small\" x=\"274\" y=\"274\">{outline_note} · CURVES DISCRETIZED</text>"
    );
    let _ = writeln!(
        out,
        "<text class=\"small\" x=\"274\" y=\"279\">KERNEL: {} · LINGMO {}</text>",
        xml_escape(kernel.name()),
        xml_escape(crate::version())
    );
    let _ = writeln!(
        out,
        "<text class=\"small\" x=\"274\" y=\"283\">TOP: X/Y · FRONT: X/Z · RIGHT: Y/Z{section_note}</text>"
    );

    let tolerance_params: Vec<&ParamRecord> = params
        .iter()
        .filter(|param| param.tolerance.is_some())
        .take(6)
        .collect();
    if !tolerance_params.is_empty() {
        let _ = writeln!(
            out,
            "<rect class=\"border\" x=\"15\" y=\"250\" width=\"245\" height=\"35\"/>"
        );
        let _ = writeln!(
            out,
            "<text class=\"small\" x=\"19\" y=\"255\">PARAMETRIC DIMENSIONS / SYMMETRIC TOLERANCES (metadata)</text>"
        );
        for (index, param) in tolerance_params.iter().enumerate() {
            let y = 260.5 + index as f64 * 4.0;
            let value = match &param.value {
                Value::Number(number) => fmt_number(*number),
                other => other.describe(),
            };
            let tolerance = param.tolerance.unwrap_or(0.0);
            let _ = writeln!(
                out,
                "<text class=\"small\" x=\"19\" y=\"{y:.3}\">{} = {} ± {}</text>",
                xml_escape(&param.name),
                xml_escape(&value),
                fmt_number(tolerance)
            );
        }
    } else {
        let _ = writeln!(
            out,
            "<text class=\"small\" x=\"15\" y=\"262\">No :tol parameter metadata</text>"
        );
    }

    let _ = writeln!(out, "</svg>");
    Ok(out)
}
