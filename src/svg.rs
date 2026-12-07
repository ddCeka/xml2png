// xml2png - Convert Android Vector Drawable XML file(s) to PNG
// Copyright (C) 2026 ddCeka
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU General Public License for more details.
//
// You should have received a copy of the GNU General Public License
// along with this program.  If not, see <https://www.gnu.org/licenses/>.

use crate::resources::ResourceResolver;
use serde::Deserialize;
use std::f64::consts::{FRAC_PI_2, TAU};
use std::fmt::Write as FmtWrite;

fn default_alpha() -> f32 {
    1.0
}

fn default_trim_end() -> f64 {
    1.0
}

#[derive(Debug, Deserialize)]
pub struct GradientItem {
    #[serde(rename = "@offset", default)]
    pub offset: f64,
    #[serde(rename = "@color", default)]
    pub color: String,
}

#[derive(Debug, Deserialize)]
pub struct Gradient {
    #[serde(rename = "@type", default)]
    pub gradient_type: String,
    #[serde(rename = "@startX", default)]
    pub start_x: f64,
    #[serde(rename = "@startY", default)]
    pub start_y: f64,
    #[serde(rename = "@endX", default)]
    pub end_x: f64,
    #[serde(rename = "@endY", default)]
    pub end_y: f64,
    #[serde(rename = "@centerX", default)]
    pub center_x: f64,
    #[serde(rename = "@centerY", default)]
    pub center_y: f64,
    #[serde(rename = "@gradientRadius", default)]
    pub gradient_radius: f64,
    #[serde(rename = "@startColor", default)]
    pub start_color: String,
    #[serde(rename = "@centerColor", default)]
    pub center_color: String,
    #[serde(rename = "@endColor", default)]
    pub end_color: String,
    #[serde(rename = "@tileMode", default)]
    pub tile_mode: String,
    #[serde(rename = "item", default)]
    pub items: Vec<GradientItem>,
}

#[derive(Debug, Deserialize)]
pub struct AaptAttr {
    #[serde(rename = "@name", default)]
    pub name: String,
    #[serde(rename = "gradient")]
    pub gradient: Option<Gradient>,
}

#[derive(Debug, Deserialize)]
pub struct VectorPath {
    #[serde(rename = "@pathData", default)]
    pub path_data: String,

    #[serde(rename = "@fillColor", default)]
    pub fill_color: String,
    #[serde(rename = "@fillAlpha", default = "default_alpha")]
    pub fill_alpha: f32,
    #[serde(rename = "@fillType", default)]
    pub fill_type: String,

    #[serde(rename = "@strokeColor", default)]
    pub stroke_color: String,
    #[serde(rename = "@strokeWidth", default)]
    pub stroke_width: f64,
    #[serde(rename = "@strokeAlpha", default = "default_alpha")]
    pub stroke_alpha: f32,
    #[serde(rename = "@strokeLineCap", default)]
    pub stroke_line_cap: String,
    #[serde(rename = "@strokeLineJoin", default)]
    pub stroke_line_join: String,
    #[serde(rename = "@strokeMiterLimit", default)]
    pub stroke_miter_limit: Option<f64>,

    #[serde(rename = "@trimPathStart", default)]
    pub trim_path_start: f64,
    #[serde(rename = "@trimPathEnd", default = "default_trim_end")]
    pub trim_path_end: f64,
    #[serde(rename = "@trimPathOffset", default)]
    pub trim_path_offset: f64,

    #[serde(rename = "attr", default)]
    pub aapt_attrs: Vec<AaptAttr>,
}

#[derive(Debug, Deserialize)]
pub struct ClipPath {
    #[serde(rename = "@pathData", default)]
    pub path_data: String,
}

fn default_scale() -> f64 {
    1.0
}

#[derive(Debug, Deserialize)]
pub struct Group {
    #[serde(rename = "@translateX", default)]
    pub translate_x: f64,
    #[serde(rename = "@translateY", default)]
    pub translate_y: f64,
    #[serde(rename = "@scaleX", default = "default_scale")]
    pub scale_x: f64,
    #[serde(rename = "@scaleY", default = "default_scale")]
    pub scale_y: f64,
    #[serde(rename = "@rotation", default)]
    pub rotation: f64,
    #[serde(rename = "@pivotX", default)]
    pub pivot_x: f64,
    #[serde(rename = "@pivotY", default)]
    pub pivot_y: f64,
    #[serde(rename = "clip-path", default)]
    pub clip_paths: Vec<ClipPath>,
    #[serde(rename = "path", default)]
    pub paths: Vec<VectorPath>,
    #[serde(rename = "group", default)]
    pub groups: Vec<Group>,
}

#[derive(Debug, Deserialize)]
#[serde(rename = "vector")]
pub struct AndroidVectorDrawable {
    #[serde(rename = "@viewportWidth", default)]
    pub width: f64,
    #[serde(rename = "@viewportHeight", default)]
    pub height: f64,
    #[serde(rename = "@alpha", default = "default_alpha")]
    pub alpha: f32,
    #[serde(rename = "@tint", default)]
    pub tint: String,
    #[serde(rename = "@tintMode", default)]
    pub tint_mode: String,
    #[serde(rename = "path", default)]
    pub paths: Vec<VectorPath>,
    #[serde(rename = "group", default)]
    pub groups: Vec<Group>,
}

/// Convert Android color format (#AARRGGBB or #ARGB) to SVG (hex_color, optional_opacity).
pub fn convert_color(android_color: &str) -> (String, Option<f32>) {
    let trimmed = android_color.trim();

    if trimmed.starts_with('#') {
        if trimmed.len() == 9 {
            if let Ok(alpha) = u8::from_str_radix(&trimmed[1..3], 16) {
                let rgb = format!("#{}", &trimmed[3..]);
                let opacity = (alpha as f32) / 255.0;
                return (rgb, Some(opacity));
            }
        } else if trimmed.len() == 5 {
            if let Ok(alpha) = u8::from_str_radix(&trimmed[1..2], 16) {
                let rgb = format!("#{}", &trimmed[2..]);
                let opacity = (alpha as f32) / 15.0;
                return (rgb, Some(opacity));
            }
        }
    }

    (trimmed.to_string(), None)
}

fn combine_opacity(hex_alpha: Option<f32>, attr_alpha: f32) -> Option<f32> {
    let combined = hex_alpha.unwrap_or(1.0) * attr_alpha.clamp(0.0, 1.0);
    if (combined - 1.0).abs() > f32::EPSILON {
        Some(combined)
    } else {
        None
    }
}

fn write_gradient_stop(defs: &mut String, offset: f64, color: &str, resolver: &ResourceResolver) {
    let resolved = resolver.resolve(color);
    let (stop_color, stop_opacity) = convert_color(resolved);
    if stop_color.is_empty() {
        return;
    }

    write!(
        defs,
        r#"<stop offset="{:.4}" stop-color="{}""#,
        offset.clamp(0.0, 1.0),
        stop_color
    )
    .unwrap();

    if let Some(opacity) = stop_opacity {
        if (opacity - 1.0).abs() > f32::EPSILON {
            write!(defs, r#" stop-opacity="{:.4}""#, opacity).unwrap();
        }
    }

    defs.push_str("/>");
}

fn write_svg_gradient(
    defs: &mut String,
    gradient: &Gradient,
    grad_counter: &mut usize,
    resolver: &ResourceResolver,
) -> String {
    *grad_counter += 1;
    let grad_id = format!("grad_{}", *grad_counter);

    let spread = match gradient.tile_mode.as_str() {
        "repeat" => r#" spreadMethod="repeat""#,
        "mirror" => r#" spreadMethod="reflect""#,
        _ => "",
    };

    if gradient.gradient_type == "radial" {
        write!(
            defs,
            r#"<radialGradient id="{}" gradientUnits="userSpaceOnUse" cx="{:.4}" cy="{:.4}" r="{:.4}"{}>"#,
            grad_id, gradient.center_x, gradient.center_y, gradient.gradient_radius, spread
        )
        .unwrap();
    } else {
        write!(
            defs,
            r#"<linearGradient id="{}" gradientUnits="userSpaceOnUse" x1="{:.4}" y1="{:.4}" x2="{:.4}" y2="{:.4}"{}>"#,
            grad_id, gradient.start_x, gradient.start_y, gradient.end_x, gradient.end_y, spread
        )
        .unwrap();
    }

    if !gradient.items.is_empty() {
        for item in &gradient.items {
            write_gradient_stop(defs, item.offset, &item.color, resolver);
        }
    } else {
        if !gradient.start_color.is_empty() {
            write_gradient_stop(defs, 0.0, &gradient.start_color, resolver);
        }
        if !gradient.center_color.is_empty() {
            write_gradient_stop(defs, 0.5, &gradient.center_color, resolver);
        }
        if !gradient.end_color.is_empty() {
            write_gradient_stop(defs, 1.0, &gradient.end_color, resolver);
        }
    }

    if gradient.gradient_type == "radial" {
        defs.push_str("</radialGradient>");
    } else {
        defs.push_str("</linearGradient>");
    }

    grad_id
}

#[derive(Clone, Copy, Debug)]
enum PathToken {
    Cmd(char),
    Num(f64),
}

fn tokenize_path(data: &str) -> Vec<PathToken> {
    let mut tokens = Vec::new();
    let bytes = data.as_bytes();
    let len = bytes.len();
    let mut i = 0;

    while i < len {
        let c = bytes[i] as char;
        if c.is_ascii_whitespace() || c == ',' {
            i += 1;
        } else if c.is_ascii_alphabetic() && c != 'e' && c != 'E' {
            tokens.push(PathToken::Cmd(c));
            i += 1;
        } else {
            let start = i;
            if bytes[i] == b'+' || bytes[i] == b'-' {
                i += 1;
            }
            let mut has_dot = false;
            while i < len {
                match bytes[i] {
                    b'0'..=b'9' => i += 1,
                    b'.' if !has_dot => {
                        has_dot = true;
                        i += 1;
                    }
                    _ => break,
                }
            }
            if i < len && (bytes[i] == b'e' || bytes[i] == b'E') {
                i += 1;
                if i < len && (bytes[i] == b'+' || bytes[i] == b'-') {
                    i += 1;
                }
                while i < len && bytes[i].is_ascii_digit() {
                    i += 1;
                }
            }
            if i > start {
                if let Ok(num) = data[start..i].parse::<f64>() {
                    tokens.push(PathToken::Num(num));
                }
            } else {
                i += 1;
            }
        }
    }

    tokens
}

const GAUSS_5_T: [f64; 5] = [
    -0.906179845938664,
    -0.5384693101056831,
    0.0,
    0.5384693101056831,
    0.906179845938664,
];

const GAUSS_5_W: [f64; 5] = [
    0.23692688505618908,
    0.47862867049936647,
    0.5688888888888889,
    0.47862867049936647,
    0.23692688505618908,
];

fn cubic_bezier_length(p0: (f64, f64), p1: (f64, f64), p2: (f64, f64), p3: (f64, f64)) -> f64 {
    let mut sum = 0.0;
    for (&ti, &wi) in GAUSS_5_T.iter().zip(GAUSS_5_W.iter()) {
        let t = 0.5 * (ti + 1.0);
        let mt = 1.0 - t;
        let dx = 3.0 * mt * mt * (p1.0 - p0.0)
            + 6.0 * mt * t * (p2.0 - p1.0)
            + 3.0 * t * t * (p3.0 - p2.0);
        let dy = 3.0 * mt * mt * (p1.1 - p0.1)
            + 6.0 * mt * t * (p2.1 - p1.1)
            + 3.0 * t * t * (p3.1 - p2.1);
        sum += wi * dx.hypot(dy);
    }
    0.5 * sum
}

fn quad_bezier_length(p0: (f64, f64), p1: (f64, f64), p2: (f64, f64)) -> f64 {
    let mut sum = 0.0;
    for (&ti, &wi) in GAUSS_5_T.iter().zip(GAUSS_5_W.iter()) {
        let t = 0.5 * (ti + 1.0);
        let mt = 1.0 - t;
        let dx = 2.0 * mt * (p1.0 - p0.0) + 2.0 * t * (p2.0 - p1.0);
        let dy = 2.0 * mt * (p1.1 - p0.1) + 2.0 * t * (p2.1 - p1.1);
        sum += wi * dx.hypot(dy);
    }
    0.5 * sum
}

fn elliptical_arc_length(
    p0: (f64, f64),
    rx_in: f64,
    ry_in: f64,
    x_axis_rotation_deg: f64,
    large_arc: bool,
    sweep: bool,
    p1: (f64, f64),
) -> f64 {
    let mut rx = rx_in.abs();
    let mut ry = ry_in.abs();
    if rx <= f64::EPSILON || ry <= f64::EPSILON {
        return (p1.0 - p0.0).hypot(p1.1 - p0.1);
    }
    if (p0.0 - p1.0).abs() <= f64::EPSILON && (p0.1 - p1.1).abs() <= f64::EPSILON {
        return 0.0;
    }

    let phi = x_axis_rotation_deg.to_radians();
    let (sin_phi, cos_phi) = phi.sin_cos();

    let dx = 0.5 * (p0.0 - p1.0);
    let dy = 0.5 * (p0.1 - p1.1);
    let x1p = cos_phi * dx + sin_phi * dy;
    let y1p = -sin_phi * dx + cos_phi * dy;

    let lambda = (x1p * x1p) / (rx * rx) + (y1p * y1p) / (ry * ry);
    if lambda > 1.0 {
        let s = lambda.sqrt();
        rx *= s;
        ry *= s;
    }

    let rx2 = rx * rx;
    let ry2 = ry * ry;
    let x1p2 = x1p * x1p;
    let y1p2 = y1p * y1p;
    let num = (rx2 * ry2 - rx2 * y1p2 - ry2 * x1p2).max(0.0);
    let den = (rx2 * y1p2 + ry2 * x1p2).max(f64::EPSILON);
    let sign = if large_arc == sweep { -1.0 } else { 1.0 };
    let coef = sign * (num / den).sqrt();

    let cxp = coef * (rx * y1p / ry);
    let cyp = coef * -(ry * x1p / rx);

    let ux = (x1p - cxp) / rx;
    let uy = (y1p - cyp) / ry;
    let vx = (-x1p - cxp) / rx;
    let vy = (-y1p - cyp) / ry;

    let theta1 = uy.atan2(ux);
    let mut dtheta = (ux * vy - uy * vx).atan2(ux * vx + uy * vy);
    if !sweep && dtheta > 0.0 {
        dtheta -= TAU;
    } else if sweep && dtheta < 0.0 {
        dtheta += TAU;
    }

    let steps = ((dtheta.abs() / FRAC_PI_2).ceil() as usize).max(1);
    let step_angle = dtheta / (steps as f64);
    let mut total = 0.0;

    for s in 0..steps {
        let a0 = theta1 + (s as f64) * step_angle;
        let half = 0.5 * step_angle;
        let mut sub_sum = 0.0;
        for (&ti, &wi) in GAUSS_5_T.iter().zip(GAUSS_5_W.iter()) {
            let theta = a0 + half * (ti + 1.0);
            let (st, ct) = theta.sin_cos();
            let dx_dt = -rx * st;
            let dy_dt = ry * ct;
            sub_sum += wi * dx_dt.hypot(dy_dt);
        }
        total += half.abs() * sub_sum;
    }

    total
}

/// Compute the total user-space arc length of an SVG path data string.
pub fn compute_path_length(path_data: &str) -> f64 {
    let tokens = tokenize_path(path_data);
    let mut idx = 0;
    let mut cmd = ' ';
    let mut cur = (0.0, 0.0);
    let mut subpath_start = (0.0, 0.0);
    let mut last_ctrl: Option<(f64, f64)> = None;
    let mut last_cmd = ' ';
    let mut total_length = 0.0;

    let next_num = |tokens: &[PathToken], idx: &mut usize| -> Option<f64> {
        if let Some(PathToken::Num(v)) = tokens.get(*idx) {
            *idx += 1;
            Some(*v)
        } else {
            None
        }
    };

    while idx < tokens.len() {
        if let PathToken::Cmd(c) = tokens[idx] {
            cmd = c;
            idx += 1;
        }

        match cmd {
            'M' | 'm' => {
                let Some(x) = next_num(&tokens, &mut idx) else {
                    break;
                };
                let Some(y) = next_num(&tokens, &mut idx) else {
                    break;
                };
                cur = if cmd == 'm' {
                    (cur.0 + x, cur.1 + y)
                } else {
                    (x, y)
                };
                subpath_start = cur;
                last_ctrl = None;
                last_cmd = cmd;
                cmd = if cmd == 'm' { 'l' } else { 'L' };
            }
            'L' | 'l' => {
                let Some(x) = next_num(&tokens, &mut idx) else {
                    break;
                };
                let Some(y) = next_num(&tokens, &mut idx) else {
                    break;
                };
                let next = if cmd == 'l' {
                    (cur.0 + x, cur.1 + y)
                } else {
                    (x, y)
                };
                total_length += (next.0 - cur.0).hypot(next.1 - cur.1);
                cur = next;
                last_ctrl = None;
                last_cmd = cmd;
            }
            'H' | 'h' => {
                let Some(x) = next_num(&tokens, &mut idx) else {
                    break;
                };
                let next_x = if cmd == 'h' { cur.0 + x } else { x };
                total_length += (next_x - cur.0).abs();
                cur.0 = next_x;
                last_ctrl = None;
                last_cmd = cmd;
            }
            'V' | 'v' => {
                let Some(y) = next_num(&tokens, &mut idx) else {
                    break;
                };
                let next_y = if cmd == 'v' { cur.1 + y } else { y };
                total_length += (next_y - cur.1).abs();
                cur.1 = next_y;
                last_ctrl = None;
                last_cmd = cmd;
            }
            'C' | 'c' => {
                let Some(x1) = next_num(&tokens, &mut idx) else {
                    break;
                };
                let Some(y1) = next_num(&tokens, &mut idx) else {
                    break;
                };
                let Some(x2) = next_num(&tokens, &mut idx) else {
                    break;
                };
                let Some(y2) = next_num(&tokens, &mut idx) else {
                    break;
                };
                let Some(x) = next_num(&tokens, &mut idx) else {
                    break;
                };
                let Some(y) = next_num(&tokens, &mut idx) else {
                    break;
                };
                let (c1, c2, next) = if cmd == 'c' {
                    (
                        (cur.0 + x1, cur.1 + y1),
                        (cur.0 + x2, cur.1 + y2),
                        (cur.0 + x, cur.1 + y),
                    )
                } else {
                    ((x1, y1), (x2, y2), (x, y))
                };
                total_length += cubic_bezier_length(cur, c1, c2, next);
                cur = next;
                last_ctrl = Some(c2);
                last_cmd = cmd;
            }
            'S' | 's' => {
                let Some(x2) = next_num(&tokens, &mut idx) else {
                    break;
                };
                let Some(y2) = next_num(&tokens, &mut idx) else {
                    break;
                };
                let Some(x) = next_num(&tokens, &mut idx) else {
                    break;
                };
                let Some(y) = next_num(&tokens, &mut idx) else {
                    break;
                };
                let c1 = match last_cmd {
                    'C' | 'c' | 'S' | 's' => {
                        let prev = last_ctrl.unwrap_or(cur);
                        (2.0 * cur.0 - prev.0, 2.0 * cur.1 - prev.1)
                    }
                    _ => cur,
                };
                let (c2, next) = if cmd == 's' {
                    ((cur.0 + x2, cur.1 + y2), (cur.0 + x, cur.1 + y))
                } else {
                    ((x2, y2), (x, y))
                };
                total_length += cubic_bezier_length(cur, c1, c2, next);
                cur = next;
                last_ctrl = Some(c2);
                last_cmd = cmd;
            }
            'Q' | 'q' => {
                let Some(x1) = next_num(&tokens, &mut idx) else {
                    break;
                };
                let Some(y1) = next_num(&tokens, &mut idx) else {
                    break;
                };
                let Some(x) = next_num(&tokens, &mut idx) else {
                    break;
                };
                let Some(y) = next_num(&tokens, &mut idx) else {
                    break;
                };
                let (c1, next) = if cmd == 'q' {
                    ((cur.0 + x1, cur.1 + y1), (cur.0 + x, cur.1 + y))
                } else {
                    ((x1, y1), (x, y))
                };
                total_length += quad_bezier_length(cur, c1, next);
                cur = next;
                last_ctrl = Some(c1);
                last_cmd = cmd;
            }
            'T' | 't' => {
                let Some(x) = next_num(&tokens, &mut idx) else {
                    break;
                };
                let Some(y) = next_num(&tokens, &mut idx) else {
                    break;
                };
                let c1 = match last_cmd {
                    'Q' | 'q' | 'T' | 't' => {
                        let prev = last_ctrl.unwrap_or(cur);
                        (2.0 * cur.0 - prev.0, 2.0 * cur.1 - prev.1)
                    }
                    _ => cur,
                };
                let next = if cmd == 't' {
                    (cur.0 + x, cur.1 + y)
                } else {
                    (x, y)
                };
                total_length += quad_bezier_length(cur, c1, next);
                cur = next;
                last_ctrl = Some(c1);
                last_cmd = cmd;
            }
            'A' | 'a' => {
                let Some(rx) = next_num(&tokens, &mut idx) else {
                    break;
                };
                let Some(ry) = next_num(&tokens, &mut idx) else {
                    break;
                };
                let Some(rot) = next_num(&tokens, &mut idx) else {
                    break;
                };
                let Some(large_arc) = next_num(&tokens, &mut idx) else {
                    break;
                };
                let Some(sweep) = next_num(&tokens, &mut idx) else {
                    break;
                };
                let Some(x) = next_num(&tokens, &mut idx) else {
                    break;
                };
                let Some(y) = next_num(&tokens, &mut idx) else {
                    break;
                };
                let next = if cmd == 'a' {
                    (cur.0 + x, cur.1 + y)
                } else {
                    (x, y)
                };
                total_length +=
                    elliptical_arc_length(cur, rx, ry, rot, large_arc != 0.0, sweep != 0.0, next);
                cur = next;
                last_ctrl = None;
                last_cmd = cmd;
            }
            'Z' | 'z' => {
                total_length += (subpath_start.0 - cur.0).hypot(subpath_start.1 - cur.1);
                cur = subpath_start;
                last_ctrl = None;
                last_cmd = cmd;
            }
            _ => {
                idx += 1;
            }
        }
    }

    total_length
}

/// Map Android's normalized [0, 1] trimPathStart/End/Offset to user-space stroke-dasharray.
fn write_trim_path(svg: &mut String, path: &VectorPath) {
    let raw_start = path.trim_path_start.clamp(0.0, 1.0);
    let raw_end = path.trim_path_end.clamp(0.0, 1.0);
    let offset = path.trim_path_offset.rem_euclid(1.0);

    let is_default = raw_start.abs() <= f64::EPSILON
        && (raw_end - 1.0).abs() <= f64::EPSILON
        && offset.abs() <= f64::EPSILON;
    if is_default {
        return;
    }

    let total_len = compute_path_length(&path.path_data);
    if total_len <= f64::EPSILON {
        return;
    }

    let span = raw_end - raw_start;
    if span <= f64::EPSILON {
        write!(svg, r#" stroke-dasharray="0 {:.6}""#, total_len).unwrap();
        return;
    }

    if (span - 1.0).abs() <= f64::EPSILON {
        return;
    }

    let start = (raw_start + offset).rem_euclid(1.0);
    let end = start + span;

    if end <= 1.0 + f64::EPSILON {
        let visible_len = span * total_len;
        if start <= f64::EPSILON {
            write!(
                svg,
                r#" stroke-dasharray="{:.6} {:.6}""#,
                visible_len, total_len
            )
            .unwrap();
        } else {
            let skip_len = start * total_len;
            write!(
                svg,
                r#" stroke-dasharray="0 {:.6} {:.6} {:.6}""#,
                skip_len, visible_len, total_len
            )
            .unwrap();
        }
    } else {
        let head_len = (end - 1.0) * total_len;
        let gap_len = (1.0 - span) * total_len;
        let tail_len = (1.0 - start) * total_len;
        write!(
            svg,
            r#" stroke-dasharray="{:.6} {:.6} {:.6} {:.6}""#,
            head_len, gap_len, tail_len, total_len
        )
        .unwrap();
    }
}

fn write_svg_path(
    svg: &mut String,
    defs: &mut String,
    path: &VectorPath,
    grad_counter: &mut usize,
    resolver: &ResourceResolver,
) {
    let fill_gradient = path
        .aapt_attrs
        .iter()
        .find(|a| a.name == "android:fillColor" || a.name == "fillColor")
        .and_then(|a| a.gradient.as_ref());

    let stroke_gradient = path
        .aapt_attrs
        .iter()
        .find(|a| a.name == "android:strokeColor" || a.name == "strokeColor")
        .and_then(|a| a.gradient.as_ref());

    write!(svg, r#"<path d="{}""#, path.path_data).unwrap();

    // <aapt:attr> gradients take precedence over solid fillColor/strokeColor attributes.
    if let Some(grad) = fill_gradient {
        let grad_id = write_svg_gradient(defs, grad, grad_counter, resolver);
        write!(svg, r#" fill="url(#{})""#, grad_id).unwrap();
        if let Some(opacity) = combine_opacity(None, path.fill_alpha) {
            write!(svg, r#" fill-opacity="{:.4}""#, opacity).unwrap();
        }
    } else {
        let resolved_fill = resolver.resolve(&path.fill_color);
        let (fill_color, fill_hex_alpha) = convert_color(resolved_fill);
        if fill_color.is_empty() {
            svg.push_str(r#" fill="none""#);
        } else {
            write!(svg, r#" fill="{}""#, fill_color).unwrap();
            if let Some(opacity) = combine_opacity(fill_hex_alpha, path.fill_alpha) {
                write!(svg, r#" fill-opacity="{:.4}""#, opacity).unwrap();
            }
        }
    }

    match path.fill_type.as_str() {
        "evenOdd" => svg.push_str(r#" fill-rule="evenodd""#),
        "nonZero" => svg.push_str(r#" fill-rule="nonzero""#),
        _ => {}
    }

    if path.stroke_width > 0.0 {
        if let Some(grad) = stroke_gradient {
            let grad_id = write_svg_gradient(defs, grad, grad_counter, resolver);
            write!(svg, r#" stroke="url(#{})""#, grad_id).unwrap();
            write!(svg, r#" stroke-width="{}""#, path.stroke_width).unwrap();
            if let Some(opacity) = combine_opacity(None, path.stroke_alpha) {
                write!(svg, r#" stroke-opacity="{:.4}""#, opacity).unwrap();
            }
            write_stroke_style(svg, path);
            write_trim_path(svg, path);
        } else {
            let resolved_stroke = resolver.resolve(&path.stroke_color);
            let (stroke_color, stroke_hex_alpha) = convert_color(resolved_stroke);
            if !stroke_color.is_empty() {
                write!(svg, r#" stroke="{}""#, stroke_color).unwrap();
                write!(svg, r#" stroke-width="{}""#, path.stroke_width).unwrap();
                if let Some(opacity) = combine_opacity(stroke_hex_alpha, path.stroke_alpha) {
                    write!(svg, r#" stroke-opacity="{:.4}""#, opacity).unwrap();
                }
                write_stroke_style(svg, path);
                write_trim_path(svg, path);
            }
        }
    }

    svg.push_str("/>");
}

fn write_stroke_style(svg: &mut String, path: &VectorPath) {
    match path.stroke_line_cap.as_str() {
        "butt" | "round" | "square" => {
            write!(svg, r#" stroke-linecap="{}""#, path.stroke_line_cap).unwrap();
        }
        _ => {}
    }

    match path.stroke_line_join.as_str() {
        "miter" | "round" | "bevel" => {
            write!(svg, r#" stroke-linejoin="{}""#, path.stroke_line_join).unwrap();
        }
        _ => {}
    }

    if let Some(miter_limit) = path.stroke_miter_limit {
        write!(svg, r#" stroke-miterlimit="{}""#, miter_limit).unwrap();
    }
}

/// Build an SVG transform attribute following Android's pivot -> scale -> rotate -> translate order.
pub fn build_group_transform(group: &Group) -> Option<String> {
    let has_translate = group.translate_x != 0.0 || group.translate_y != 0.0;
    let has_rotation = group.rotation != 0.0;
    let has_scale =
        (group.scale_x - 1.0).abs() > f64::EPSILON || (group.scale_y - 1.0).abs() > f64::EPSILON;
    let has_pivot = group.pivot_x != 0.0 || group.pivot_y != 0.0;

    if !has_translate && !has_rotation && !has_scale {
        return None;
    }

    let mut ops = Vec::new();
    if has_translate || has_pivot {
        ops.push(format!(
            "translate({:.4}, {:.4})",
            group.translate_x + group.pivot_x,
            group.translate_y + group.pivot_y
        ));
    }
    if has_rotation {
        ops.push(format!("rotate({:.4})", group.rotation));
    }
    if has_scale {
        ops.push(format!("scale({:.4}, {:.4})", group.scale_x, group.scale_y));
    }
    if has_pivot {
        ops.push(format!(
            "translate({:.4}, {:.4})",
            -group.pivot_x, -group.pivot_y
        ));
    }

    Some(ops.join(" "))
}

fn write_svg_group(
    svg: &mut String,
    defs: &mut String,
    group: &Group,
    clip_counter: &mut usize,
    grad_counter: &mut usize,
    resolver: &ResourceResolver,
) {
    match build_group_transform(group) {
        Some(transform) => write!(svg, r#"<g transform="{}">"#, transform).unwrap(),
        None => svg.push_str("<g>"),
    }

    let mut active_clips = 0;
    for clip in &group.clip_paths {
        if !clip.path_data.trim().is_empty() {
            *clip_counter += 1;
            let clip_id = format!("clip_{}", *clip_counter);
            write!(
                defs,
                r#"<clipPath id="{}"><path d="{}"/></clipPath>"#,
                clip_id, clip.path_data
            )
            .unwrap();
            write!(svg, r#"<g clip-path="url(#{})">"#, clip_id).unwrap();
            active_clips += 1;
        }
    }

    for path in &group.paths {
        write_svg_path(svg, defs, path, grad_counter, resolver);
    }

    for child_group in &group.groups {
        write_svg_group(svg, defs, child_group, clip_counter, grad_counter, resolver);
    }

    for _ in 0..active_clips {
        svg.push_str("</g>");
    }

    svg.push_str("</g>");
}

pub fn drawable_to_svg(drawable: &AndroidVectorDrawable, resolver: &ResourceResolver) -> String {
    let mut defs = String::new();
    let mut body = String::new();
    let mut clip_counter = 0;
    let mut grad_counter = 0;

    for path in &drawable.paths {
        write_svg_path(&mut body, &mut defs, path, &mut grad_counter, resolver);
    }

    for group in &drawable.groups {
        write_svg_group(
            &mut body,
            &mut defs,
            group,
            &mut clip_counter,
            &mut grad_counter,
            resolver,
        );
    }

    let mut svg = String::new();
    write!(
        &mut svg,
        r#"<svg viewBox="0 0 {:.1} {:.1}" xmlns="http://www.w3.org/2000/svg">"#,
        drawable.width, drawable.height
    )
    .unwrap();

    if !defs.is_empty() {
        write!(&mut svg, "<defs>{}</defs>", defs).unwrap();
    }

    svg.push_str(&body);
    svg.push_str("</svg>");
    svg
}

#[cfg(test)]
mod tests {
    use super::*;
    use quick_xml::de::from_str;
    use resvg::usvg;

    #[test]
    fn test_convert_color_formats() {
        assert_eq!(convert_color("#FF0000"), ("#FF0000".to_string(), None));

        let (hex, alpha) = convert_color("#80FF0000");
        assert_eq!(hex, "#FF0000");
        assert!((alpha.unwrap() - (128.0 / 255.0)).abs() < 0.001);

        let (hex_short, alpha_short) = convert_color("#8F00");
        assert_eq!(hex_short, "#F00");
        assert!((alpha_short.unwrap() - (8.0 / 15.0)).abs() < 0.001);
    }

    #[test]
    fn test_group_transform_order() {
        let group = Group {
            translate_x: 10.0,
            translate_y: 20.0,
            scale_x: 2.0,
            scale_y: 2.0,
            rotation: 45.0,
            pivot_x: 12.0,
            pivot_y: 12.0,
            clip_paths: vec![],
            paths: vec![],
            groups: vec![],
        };
        let transform = build_group_transform(&group).unwrap();
        assert_eq!(
            transform,
            "translate(22.0000, 32.0000) rotate(45.0000) scale(2.0000, 2.0000) translate(-12.0000, -12.0000)"
        );
    }

    #[test]
    fn test_drawable_to_svg_generation() {
        let xml = r##"
        <vector xmlns:android="http://schemas.android.com/apk/res/android"
            android:width="24dp"
            android:height="24dp"
            android:viewportWidth="24.0"
            android:viewportHeight="24.0">
            <group android:name="g1" android:translateX="2">
                <clip-path android:pathData="M0,0h24v24h-24z"/>
                <path
                    android:fillColor="#80FF5722"
                    android:fillAlpha="0.5"
                    android:fillType="evenOdd"
                    android:strokeColor="#000000"
                    android:strokeWidth="1.5"
                    android:strokeLineCap="round"
                    android:strokeLineJoin="bevel"
                    android:strokeMiterLimit="8"
                    android:pathData="M12,2L2,22h20L12,2z"/>
            </group>
        </vector>
        "##;

        let resolver = ResourceResolver::default();
        let drawable: AndroidVectorDrawable = from_str(xml).unwrap();
        let svg = drawable_to_svg(&drawable, &resolver);

        assert!(svg.contains(r#"viewBox="0 0 24.0 24.0""#));
        assert!(svg.contains(r#"<clipPath id="clip_1"><path d="M0,0h24v24h-24z"/></clipPath>"#));
        assert!(svg.contains(r##"fill="#FF5722""##));
        assert!(svg.contains(r#"fill-rule="evenodd""#));
        assert!(svg.contains(r#"stroke-linecap="round""#));
        assert!(svg.contains(r#"stroke-linejoin="bevel""#));
        assert!(svg.contains(r#"stroke-miterlimit="8""#));

        let tree = usvg::Tree::from_str(&svg, &usvg::Options::default());
        assert!(tree.is_ok());
    }

    #[test]
    fn test_linear_and_radial_gradient_fills() {
        let xml = r##"
        <vector xmlns:android="http://schemas.android.com/apk/res/android"
            xmlns:aapt="http://schemas.android.com/aapt"
            android:viewportWidth="24"
            android:viewportHeight="24">
            <path android:pathData="M0,0h24v24h-24z">
                <aapt:attr name="android:fillColor">
                    <gradient
                        android:type="linear"
                        android:startX="0"
                        android:startY="0"
                        android:endX="24"
                        android:endY="24">
                        <item android:offset="0.0" android:color="#FFFF0000"/>
                        <item android:offset="1.0" android:color="#800000FF"/>
                    </gradient>
                </aapt:attr>
            </path>
            <path
                android:strokeWidth="2"
                android:pathData="M12,12m-6,0a6,6 0 1,0 12,0a6,6 0 1,0 -12,0">
                <aapt:attr name="android:strokeColor">
                    <gradient
                        android:type="radial"
                        android:centerX="12"
                        android:centerY="12"
                        android:gradientRadius="6"
                        android:startColor="#FF00FF00"
                        android:endColor="#FF000000"/>
                </aapt:attr>
            </path>
        </vector>
        "##;

        let resolver = ResourceResolver::default();
        let drawable: AndroidVectorDrawable = from_str(xml).unwrap();
        let svg = drawable_to_svg(&drawable, &resolver);

        assert!(svg.contains(r#"<linearGradient id="grad_1""#));
        assert!(svg.contains(r#"fill="url(#grad_1)""#));
        assert!(svg.contains(r#"<radialGradient id="grad_2""#));

        let tree = usvg::Tree::from_str(&svg, &usvg::Options::default());
        assert!(tree.is_ok());
    }

    #[test]
    fn test_trim_path_rendering() {
        assert!((compute_path_length("M0,2.5L4,2.5") - 4.0).abs() < 1e-6);

        let xml = r##"
        <vector xmlns:android="http://schemas.android.com/apk/res/android"
            android:viewportWidth="4"
            android:viewportHeight="4">
            <path
                android:strokeColor="#FF00FF00"
                android:strokeWidth="2"
                android:trimPathStart="0.25"
                android:trimPathEnd="0.75"
                android:trimPathOffset="0.25"
                android:pathData="M0,2.5L4,2.5"/>
        </vector>
        "##;

        let resolver = ResourceResolver::default();
        let drawable: AndroidVectorDrawable = from_str(xml).unwrap();
        let svg = drawable_to_svg(&drawable, &resolver);

        assert!(svg.contains(r#"stroke-dasharray="0 2.000000 2.000000 4.000000""#));
        let tree = usvg::Tree::from_str(&svg, &usvg::Options::default());
        assert!(tree.is_ok());
    }
}
