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

use clap::Parser;
use quick_xml::de::from_str;
use quick_xml::events::Event;
use quick_xml::Reader;
use rayon::prelude::*;
use resvg::{tiny_skia, usvg};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::fmt::Write as FmtWrite;
use std::fs;
use std::path::{Path, PathBuf};
use std::process;
use std::sync::atomic::{AtomicUsize, Ordering};

#[derive(Parser, Debug)]
#[command(about = "Convert Android Vector Drawable XML file(s) to PNG")]
struct Args {
    /// Input android vector xml file or directory (flag)
    #[arg(long = "input")]
    input_flag: Option<PathBuf>,

    /// Output png file or directory (flag)
    #[arg(long = "output")]
    output_flag: Option<PathBuf>,

    /// Output width and height in pixels
    #[arg(short, long, default_value_t = 512, value_parser = clap::value_parser!(u32).range(1..))]
    size: u32,

    /// Recursively search subdirectories when input is a directory
    #[arg(short, long)]
    recursive: bool,

    /// Override root tint color (e.g. "#FF0000", "#80FFFFFF", or "@color/accent")
    #[arg(short, long)]
    tint: Option<String>,

    /// Additional Android res/ directory to scan for values/colors.xml (can be repeated)
    #[arg(long = "res")]
    res_dirs: Vec<PathBuf>,

    /// Prefer values-night/colors.xml over default values/colors.xml when resolving @color/
    #[arg(long)]
    night: bool,

    /// Positional arguments: [INPUT] [OUTPUT]
    #[arg(value_name = "ARGS")]
    positional: Vec<PathBuf>,
}

#[derive(Debug, Default, Clone)]
struct ResourceResolver {
    colors: HashMap<String, String>,
}

impl ResourceResolver {
    fn from_paths(input_path: &Path, extra_res_dirs: &[PathBuf], night: bool) -> Self {
        let mut resolver = Self::default();
        let mut seen_res_dirs = HashSet::new();

        if let Some(detected) = Self::find_res_dir(input_path) {
            if seen_res_dirs.insert(detected.clone()) {
                resolver.load_res_dir(&detected, night);
            }
        }

        for dir in extra_res_dirs {
            if dir.is_dir() && seen_res_dirs.insert(dir.clone()) {
                resolver.load_res_dir(dir, night);
            }
        }

        resolver
    }

    fn find_res_dir(start: &Path) -> Option<PathBuf> {
        let mut current = if start.is_file() {
            start.parent()?.to_path_buf()
        } else {
            start.to_path_buf()
        };

        for _ in 0..5 {
            if current.file_name().and_then(|n| n.to_str()) == Some("res") {
                return Some(current);
            }
            let candidate_res = current.join("res");
            if candidate_res.is_dir() {
                return Some(candidate_res);
            }
            if !current.pop() {
                break;
            }
        }
        None
    }

    fn load_res_dir(&mut self, res_dir: &Path, night: bool) {
        let values_dir = res_dir.join("values");
        if values_dir.is_dir() {
            self.load_values_folder(&values_dir);
        }

        if night {
            let night_dir = res_dir.join("values-night");
            if night_dir.is_dir() {
                self.load_values_folder(&night_dir);
            }
        }
    }

    fn load_values_folder(&mut self, folder: &Path) {
        let Ok(entries) = fs::read_dir(folder) else {
            return;
        };

        let mut files: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.is_file()
                    && p.extension()
                        .map(|ext| ext.eq_ignore_ascii_case("xml"))
                        .unwrap_or(false)
            })
            .collect();
        files.sort();

        for file in files {
            if let Ok(xml) = fs::read_to_string(&file) {
                self.parse_colors_xml(&xml);
            }
        }
    }

    fn parse_colors_xml(&mut self, xml: &str) {
        let mut reader = Reader::from_str(xml);
        reader.config_mut().trim_text(true);

        let mut current_color_name: Option<String> = None;

        loop {
            match reader.read_event() {
                Ok(Event::Start(ref e)) if e.name().as_ref() == b"color" => {
                    current_color_name = None;
                    for attr in e.attributes().flatten() {
                        if attr.key.as_ref() == b"name" {
                            if let Ok(val) = attr.unescape_value() {
                                current_color_name = Some(val.into_owned());
                            }
                        }
                    }
                }
                Ok(Event::Text(e)) => {
                    if let Some(ref name) = current_color_name {
                        if let Ok(text) = e.unescape() {
                            self.colors.insert(name.clone(), text.trim().to_string());
                        }
                    }
                }
                Ok(Event::End(ref e)) if e.name().as_ref() == b"color" => {
                    current_color_name = None;
                }
                Ok(Event::Eof) | Err(_) => break,
                _ => {}
            }
        }
    }

    /// Resolve `@color/name` references recursively with cycle protection.
    fn resolve<'a>(&'a self, value: &'a str) -> &'a str {
        let mut current = value.trim();
        if !current.starts_with("@color/") {
            return current;
        }

        let mut visited = HashSet::new();

        while let Some(name) = current.strip_prefix("@color/") {
            if !visited.insert(name) {
                break;
            }
            match self.colors.get(name) {
                Some(resolved) => current = resolved.trim(),
                None => break,
            }
        }

        current
    }
}

fn default_alpha() -> f32 {
    1.0
}

#[derive(Debug, Deserialize)]
struct GradientItem {
    #[serde(rename = "@offset", default)]
    offset: f64,
    #[serde(rename = "@color", default)]
    color: String,
}

#[derive(Debug, Deserialize)]
struct Gradient {
    #[serde(rename = "@type", default)]
    gradient_type: String,
    #[serde(rename = "@startX", default)]
    start_x: f64,
    #[serde(rename = "@startY", default)]
    start_y: f64,
    #[serde(rename = "@endX", default)]
    end_x: f64,
    #[serde(rename = "@endY", default)]
    end_y: f64,
    #[serde(rename = "@centerX", default)]
    center_x: f64,
    #[serde(rename = "@centerY", default)]
    center_y: f64,
    #[serde(rename = "@gradientRadius", default)]
    gradient_radius: f64,
    #[serde(rename = "@startColor", default)]
    start_color: String,
    #[serde(rename = "@centerColor", default)]
    center_color: String,
    #[serde(rename = "@endColor", default)]
    end_color: String,
    #[serde(rename = "@tileMode", default)]
    tile_mode: String,
    #[serde(rename = "item", default)]
    items: Vec<GradientItem>,
}

#[derive(Debug, Deserialize)]
struct AaptAttr {
    #[serde(rename = "@name", default)]
    name: String,
    #[serde(rename = "gradient")]
    gradient: Option<Gradient>,
}

#[derive(Debug, Deserialize)]
struct VectorPath {
    #[serde(rename = "@pathData", default)]
    path_data: String,

    #[serde(rename = "@fillColor", default)]
    fill_color: String,
    #[serde(rename = "@fillAlpha", default = "default_alpha")]
    fill_alpha: f32,
    #[serde(rename = "@fillType", default)]
    fill_type: String,

    #[serde(rename = "@strokeColor", default)]
    stroke_color: String,
    #[serde(rename = "@strokeWidth", default)]
    stroke_width: f64,
    #[serde(rename = "@strokeAlpha", default = "default_alpha")]
    stroke_alpha: f32,
    #[serde(rename = "@strokeLineCap", default)]
    stroke_line_cap: String,
    #[serde(rename = "@strokeLineJoin", default)]
    stroke_line_join: String,
    #[serde(rename = "@strokeMiterLimit", default)]
    stroke_miter_limit: Option<f64>,

    #[serde(rename = "attr", default)]
    aapt_attrs: Vec<AaptAttr>,
}

#[derive(Debug, Deserialize)]
struct ClipPath {
    #[serde(rename = "@pathData", default)]
    path_data: String,
}

fn default_scale() -> f64 {
    1.0
}

#[derive(Debug, Deserialize)]
struct Group {
    #[serde(rename = "@translateX", default)]
    translate_x: f64,
    #[serde(rename = "@translateY", default)]
    translate_y: f64,
    #[serde(rename = "@scaleX", default = "default_scale")]
    scale_x: f64,
    #[serde(rename = "@scaleY", default = "default_scale")]
    scale_y: f64,
    #[serde(rename = "@rotation", default)]
    rotation: f64,
    #[serde(rename = "@pivotX", default)]
    pivot_x: f64,
    #[serde(rename = "@pivotY", default)]
    pivot_y: f64,
    #[serde(rename = "clip-path", default)]
    clip_paths: Vec<ClipPath>,
    #[serde(rename = "path", default)]
    paths: Vec<VectorPath>,
    #[serde(rename = "group", default)]
    groups: Vec<Group>,
}

#[derive(Debug, Deserialize)]
#[serde(rename = "vector")]
struct AndroidVectorDrawable {
    #[serde(rename = "@viewportWidth", default)]
    width: f64,
    #[serde(rename = "@viewportHeight", default)]
    height: f64,
    #[serde(rename = "@alpha", default = "default_alpha")]
    alpha: f32,
    #[serde(rename = "@tint", default)]
    tint: String,
    #[serde(rename = "@tintMode", default)]
    tint_mode: String,
    #[serde(rename = "path", default)]
    paths: Vec<VectorPath>,
    #[serde(rename = "group", default)]
    groups: Vec<Group>,
}

/// Convert Android color format (#AARRGGBB or #ARGB) to SVG (hex_color, optional_opacity).
fn convert_color(android_color: &str) -> (String, Option<f32>) {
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

fn parse_hex_rgba(color: &str) -> Option<(u8, u8, u8, u8)> {
    let hex = color.trim().strip_prefix('#')?;
    match hex.len() {
        3 => {
            let r = u8::from_str_radix(&hex[0..1], 16).ok()? * 17;
            let g = u8::from_str_radix(&hex[1..2], 16).ok()? * 17;
            let b = u8::from_str_radix(&hex[2..3], 16).ok()? * 17;
            Some((r, g, b, 255))
        }
        4 => {
            let a = u8::from_str_radix(&hex[0..1], 16).ok()? * 17;
            let r = u8::from_str_radix(&hex[1..2], 16).ok()? * 17;
            let g = u8::from_str_radix(&hex[2..3], 16).ok()? * 17;
            let b = u8::from_str_radix(&hex[3..4], 16).ok()? * 17;
            Some((r, g, b, a))
        }
        6 => {
            let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
            let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
            let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
            Some((r, g, b, 255))
        }
        8 => {
            let a = u8::from_str_radix(&hex[0..2], 16).ok()?;
            let r = u8::from_str_radix(&hex[2..4], 16).ok()?;
            let g = u8::from_str_radix(&hex[4..6], 16).ok()?;
            let b = u8::from_str_radix(&hex[6..8], 16).ok()?;
            Some((r, g, b, a))
        }
        _ => None,
    }
}

/// Apply Android's Porter-Duff tint modes and root alpha directly to the premultiplied pixmap.
fn apply_tint_and_alpha(
    pixmap: &mut tiny_skia::Pixmap,
    tint: Option<(u8, u8, u8, u8)>,
    tint_mode: &str,
    root_alpha: f32,
) {
    let clamped_alpha = root_alpha.clamp(0.0, 1.0);
    let has_alpha = (clamped_alpha - 1.0).abs() > f32::EPSILON;

    if tint.is_none() && !has_alpha {
        return;
    }

    let mode = if tint_mode.is_empty() {
        "src_in"
    } else {
        tint_mode
    };

    for px in pixmap.pixels_mut() {
        let da = px.alpha() as f32 / 255.0;
        let (mut dr, mut dg, mut db) = if px.alpha() > 0 {
            (
                px.red() as f32 / px.alpha() as f32,
                px.green() as f32 / px.alpha() as f32,
                px.blue() as f32 / px.alpha() as f32,
            )
        } else {
            (0.0, 0.0, 0.0)
        };
        let mut out_a = da;

        if let Some((tr, tg, tb, ta)) = tint {
            let sr = tr as f32 / 255.0;
            let sg = tg as f32 / 255.0;
            let sb = tb as f32 / 255.0;
            let sa = ta as f32 / 255.0;

            match mode {
                "src_in" => {
                    out_a = sa * da;
                    dr = sr;
                    dg = sg;
                    db = sb;
                }
                "src_atop" => {
                    out_a = da;
                    if da > 0.0 {
                        dr = sr * sa + dr * (1.0 - sa);
                        dg = sg * sa + dg * (1.0 - sa);
                        db = sb * sa + db * (1.0 - sa);
                    }
                }
                "multiply" => {
                    // Android PorterDuff.Mode.MULTIPLY: [Sa * Da, Sc * Dc]
                    out_a = sa * da;
                    dr = sr * dr;
                    dg = sg * dg;
                    db = sb * db;
                }
                "screen" => {
                    out_a = sa + da - sa * da;
                    if out_a > 0.0 {
                        let pr = sr * sa + dr * da - (sr * sa) * (dr * da);
                        let pg = sg * sa + dg * da - (sg * sa) * (dg * da);
                        let pb = sb * sa + db * da - (sb * sa) * (db * da);
                        dr = pr / out_a;
                        dg = pg / out_a;
                        db = pb / out_a;
                    }
                }
                "add" => {
                    out_a = (sa + da).min(1.0);
                    if out_a > 0.0 {
                        let pr = (sr * sa + dr * da).min(1.0);
                        let pg = (sg * sa + dg * da).min(1.0);
                        let pb = (sb * sa + db * da).min(1.0);
                        dr = pr / out_a;
                        dg = pg / out_a;
                        db = pb / out_a;
                    }
                }
                _ => {
                    out_a = sa * da;
                    dr = sr;
                    dg = sg;
                    db = sb;
                }
            }
        }

        out_a *= clamped_alpha;

        let a_u8 = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
        let r_u8 = (dr * out_a * 255.0).round().clamp(0.0, 255.0) as u8;
        let g_u8 = (dg * out_a * 255.0).round().clamp(0.0, 255.0) as u8;
        let b_u8 = (db * out_a * 255.0).round().clamp(0.0, 255.0) as u8;

        if let Some(premul) = tiny_skia::PremultipliedColorU8::from_rgba(r_u8, g_u8, b_u8, a_u8) {
            *px = premul;
        }
    }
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
fn build_group_transform(group: &Group) -> Option<String> {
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

fn drawable_to_svg(drawable: &AndroidVectorDrawable, resolver: &ResourceResolver) -> String {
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

fn resolve_tint(
    raw_tint: &str,
    resolver: &ResourceResolver,
) -> Result<Option<(u8, u8, u8, u8)>, String> {
    let trimmed = raw_tint.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }

    let resolved = resolver.resolve(trimmed);
    if resolved.starts_with("@color/") {
        return Err(format!("Unresolved tint color resource '{}'", trimmed));
    }

    parse_hex_rgba(resolved)
        .map(Some)
        .ok_or_else(|| format!("Invalid tint color '{}'", trimmed))
}

fn convert_file(
    input_path: &Path,
    output_path: &Path,
    size: u32,
    tint_override: Option<&str>,
    resolver: &ResourceResolver,
) -> Result<(), String> {
    let xml_content = fs::read_to_string(input_path)
        .map_err(|e| format!("Failed to read '{}': {}", input_path.display(), e))?;

    let drawable: AndroidVectorDrawable = from_str(&xml_content)
        .map_err(|e| format!("Failed to parse XML '{}': {}", input_path.display(), e))?;

    if drawable.width <= 0.0 || drawable.height <= 0.0 {
        return Err(format!(
            "Skipping '{}': invalid or missing viewportWidth/viewportHeight",
            input_path.display()
        ));
    }

    let effective_tint_raw = tint_override.unwrap_or(drawable.tint.as_str());
    let parsed_tint = resolve_tint(effective_tint_raw, resolver)?;

    let svg = drawable_to_svg(&drawable, resolver);

    if let Some(parent) = output_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Failed to create directory '{}': {}", parent.display(), e))?;
        }
    }

    let options = usvg::Options::default();
    let tree = usvg::Tree::from_str(&svg, &options)
        .map_err(|e| format!("Failed to parse SVG for '{}': {}", input_path.display(), e))?;

    let mut pixmap = tiny_skia::Pixmap::new(size, size)
        .ok_or_else(|| format!("Failed to allocate {}x{} pixel buffer", size, size))?;

    let sx = size as f32 / tree.size().width();
    let sy = size as f32 / tree.size().height();
    let transform = tiny_skia::Transform::from_scale(sx, sy);

    resvg::render(&tree, transform, &mut pixmap.as_mut());

    apply_tint_and_alpha(
        &mut pixmap,
        parsed_tint,
        &drawable.tint_mode,
        drawable.alpha,
    );

    pixmap
        .save_png(output_path)
        .map_err(|e| format!("Failed to save '{}': {}", output_path.display(), e))
}

fn collect_xml_files(dir: &Path, recursive: bool, out: &mut Vec<PathBuf>) -> Result<(), String> {
    let entries = fs::read_dir(dir)
        .map_err(|e| format!("Failed to read directory '{}': {}", dir.display(), e))?;

    for entry in entries {
        let entry = entry.map_err(|e| format!("Directory entry error: {}", e))?;
        let path = entry.path();

        if path.is_dir() && recursive {
            collect_xml_files(&path, true, out)?;
        } else if path.is_file() {
            if let Some(ext) = path.extension() {
                if ext.eq_ignore_ascii_case("xml") {
                    out.push(path);
                }
            }
        }
    }
    Ok(())
}

fn main() {
    let args = Args::parse();

    let input_file = args.input_flag.or_else(|| args.positional.first().cloned());

    let input_path = match input_file {
        Some(path) if !path.as_os_str().is_empty() => path,
        _ => {
            println!("Missing input file or directory name (android xml vector drawable).");
            process::exit(11);
        }
    };

    let output_arg = args.output_flag.or_else(|| args.positional.get(1).cloned());

    if !input_path.exists() {
        println!(
            "Error opening path: '{}' does not exist",
            input_path.display()
        );
        process::exit(22);
    }

    let tint_override = args.tint.as_deref();
    let resolver = ResourceResolver::from_paths(&input_path, &args.res_dirs, args.night);

    if let Some(raw_tint) = tint_override {
        if let Err(err) = resolve_tint(raw_tint, &resolver) {
            eprintln!("{}", err);
            process::exit(22);
        }
    }

    if input_path.is_dir() {
        let out_dir = output_arg.unwrap_or_else(|| input_path.clone());
        let mut xml_files = Vec::new();

        if let Err(err) = collect_xml_files(&input_path, args.recursive, &mut xml_files) {
            eprintln!("{}", err);
            process::exit(22);
        }

        if xml_files.is_empty() {
            println!("No .xml files found in '{}'.", input_path.display());
            return;
        }

        let converted = AtomicUsize::new(0);
        let failed = AtomicUsize::new(0);

        xml_files.par_iter().for_each(|xml_path| {
            let rel_path = xml_path.strip_prefix(&input_path).unwrap_or(xml_path);
            let target_png = out_dir.join(rel_path).with_extension("png");

            match convert_file(xml_path, &target_png, args.size, tint_override, &resolver) {
                Ok(()) => {
                    converted.fetch_add(1, Ordering::Relaxed);
                }
                Err(err) => {
                    eprintln!("{}", err);
                    failed.fetch_add(1, Ordering::Relaxed);
                }
            }
        });

        println!(
            "Batch complete: {} converted, {} failed.",
            converted.load(Ordering::Relaxed),
            failed.load(Ordering::Relaxed)
        );
    } else {
        let output_path = output_arg.unwrap_or_else(|| input_path.with_extension("png"));

        if let Err(err) = convert_file(
            &input_path,
            &output_path,
            args.size,
            tint_override,
            &resolver,
        ) {
            eprintln!("{}", err);
            process::exit(22);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn test_convert_color_formats() {
        assert_eq!(
            convert_color("#FF112233"),
            ("#112233".to_string(), Some(1.0))
        );

        let (hex, alpha) = convert_color("#80FF0000");
        assert_eq!(hex, "#FF0000");
        assert!((alpha.unwrap() - (128.0 / 255.0)).abs() < 1e-4);

        let (hex_short, alpha_short) = convert_color("#8F00");
        assert_eq!(hex_short, "#F00");
        assert!((alpha_short.unwrap() - (8.0 / 15.0)).abs() < 1e-4);

        assert_eq!(convert_color("#00AAFF"), ("#00AAFF".to_string(), None));
    }

    #[test]
    fn test_parse_hex_rgba() {
        assert_eq!(parse_hex_rgba("#F00"), Some((255, 0, 0, 255)));
        assert_eq!(parse_hex_rgba("#80F0"), Some((0, 255, 0, 136)));
        assert_eq!(parse_hex_rgba("#112233"), Some((0x11, 0x22, 0x33, 255)));
        assert_eq!(parse_hex_rgba("#80112233"), Some((0x11, 0x22, 0x33, 0x80)));
        assert_eq!(parse_hex_rgba("?attr/colorControlNormal"), None);
    }

    #[test]
    fn test_resolve_tint_validation() {
        let resolver = ResourceResolver::default();
        assert_eq!(resolve_tint("", &resolver), Ok(None));
        assert_eq!(
            resolve_tint("#FF0000", &resolver),
            Ok(Some((255, 0, 0, 255)))
        );
        assert!(resolve_tint("not-a-color", &resolver).is_err());
        assert!(resolve_tint("@color/missing", &resolver).is_err());
    }

    #[test]
    fn test_group_transform_order() {
        let identity = Group {
            translate_x: 0.0,
            translate_y: 0.0,
            scale_x: 1.0,
            scale_y: 1.0,
            rotation: 0.0,
            pivot_x: 0.0,
            pivot_y: 0.0,
            clip_paths: vec![],
            paths: vec![],
            groups: vec![],
        };
        assert_eq!(build_group_transform(&identity), None);

        let transformed = Group {
            translate_x: 4.0,
            translate_y: 6.0,
            scale_x: 2.0,
            scale_y: 0.5,
            rotation: 45.0,
            pivot_x: 12.0,
            pivot_y: 12.0,
            clip_paths: vec![],
            paths: vec![],
            groups: vec![],
        };
        assert_eq!(
            build_group_transform(&transformed).as_deref(),
            Some("translate(16.0000, 18.0000) rotate(45.0000) scale(2.0000, 0.5000) translate(-12.0000, -12.0000)")
        );
    }

    #[test]
    fn test_drawable_to_svg_generation() {
        let xml = r##"
        <vector xmlns:android="http://schemas.android.com/apk/res/android"
            android:viewportWidth="24"
            android:viewportHeight="24">
            <group
                android:translateX="2"
                android:pivotX="10"
                android:pivotY="10"
                android:rotation="90">
                <clip-path android:pathData="M0,0h24v24h-24z" />
                <path
                    android:pathData="M2,2L22,22"
                    android:fillColor="#80FF0000"
                    android:fillType="evenOdd"
                    android:strokeColor="#00FF00"
                    android:strokeWidth="2.5"
                    android:strokeLineCap="round" />
            </group>
        </vector>
        "##;

        let drawable: AndroidVectorDrawable = from_str(xml).expect("XML should parse");
        let svg = drawable_to_svg(&drawable, &ResourceResolver::default());

        assert!(svg.contains(r#"viewBox="0 0 24.0 24.0""#));
        assert!(svg.contains(
            r#"<defs><clipPath id="clip_1"><path d="M0,0h24v24h-24z"/></clipPath></defs>"#
        ));
        assert!(svg.contains(r#"<g transform="translate(12.0000, 10.0000) rotate(90.0000) translate(-10.0000, -10.0000)">"#));
        assert!(svg.contains(r#"<g clip-path="url(#clip_1)">"#));
        assert!(svg.contains(r##"fill="#FF0000""##));
        assert!(svg.contains(r#"fill-opacity="0.5020""#));
        assert!(svg.contains(r#"fill-rule="evenodd""#));
        assert!(svg.contains(r##"stroke="#00FF00""##));
        assert!(svg.contains(r#"stroke-width="2.5""#));
        assert!(svg.contains(r#"stroke-linecap="round""#));
    }

    #[test]
    fn test_linear_and_radial_gradient_fills() {
        let xml = r##"
        <vector xmlns:android="http://schemas.android.com/apk/res/android"
            xmlns:aapt="http://schemas.android.com/aapt"
            android:viewportWidth="108"
            android:viewportHeight="108">
            <path android:pathData="M0,0h108v108h-108z">
                <aapt:attr name="android:fillColor">
                    <gradient
                        android:type="linear"
                        android:startX="0"
                        android:startY="0"
                        android:endX="108"
                        android:endY="108"
                        android:tileMode="mirror">
                        <item android:offset="0.0" android:color="#FFFF5500" />
                        <item android:offset="1.0" android:color="#800055FF" />
                    </gradient>
                </aapt:attr>
            </path>
            <path android:pathData="M54,54m-30,0a30,30 0,1 1,60 0a30,30 0,1 1,-60 0">
                <aapt:attr name="android:fillColor">
                    <gradient
                        android:type="radial"
                        android:centerX="54"
                        android:centerY="54"
                        android:gradientRadius="30"
                        android:startColor="#FFFFFFFF"
                        android:endColor="#00FFFFFF" />
                </aapt:attr>
            </path>
        </vector>
        "##;

        let drawable: AndroidVectorDrawable = from_str(xml).expect("Gradient XML should parse");
        let svg = drawable_to_svg(&drawable, &ResourceResolver::default());

        assert!(svg.contains(r#"<linearGradient id="grad_1" gradientUnits="userSpaceOnUse" x1="0.0000" y1="0.0000" x2="108.0000" y2="108.0000" spreadMethod="reflect">"#));
        assert!(svg.contains(r##"<stop offset="0.0000" stop-color="#FF5500"/>"##));
        assert!(
            svg.contains(r##"<stop offset="1.0000" stop-color="#0055FF" stop-opacity="0.5020"/>"##)
        );
        assert!(svg.contains(r#"fill="url(#grad_1)""#));

        assert!(svg.contains(r#"<radialGradient id="grad_2" gradientUnits="userSpaceOnUse" cx="54.0000" cy="54.0000" r="30.0000">"#));
        assert!(
            svg.contains(r##"<stop offset="1.0000" stop-color="#FFFFFF" stop-opacity="0.0000"/>"##)
        );
        assert!(svg.contains(r#"fill="url(#grad_2)""#));

        let tree = usvg::Tree::from_str(&svg, &usvg::Options::default());
        assert!(
            tree.is_ok(),
            "Generated gradient SVG should be valid for usvg"
        );
    }

    #[test]
    fn test_resource_resolution_day_night_and_aliases() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let base_dir = std::env::temp_dir().join(format!("xml2png_res_test_{}", nanos));
        let values_dir = base_dir.join("res/values");
        let night_dir = base_dir.join("res/values-night");
        let drawable_dir = base_dir.join("res/drawable");

        fs::create_dir_all(&values_dir).unwrap();
        fs::create_dir_all(&night_dir).unwrap();
        fs::create_dir_all(&drawable_dir).unwrap();

        fs::write(
            values_dir.join("colors.xml"),
            r##"
            <resources>
                <color name="md_theme_primary">#6750A4</color>
                <color name="ic_launcher_background">@color/md_theme_primary</color>
            </resources>
            "##,
        )
        .unwrap();

        fs::write(
            night_dir.join("colors.xml"),
            r##"
            <resources>
                <color name="md_theme_primary">#D0BCFF</color>
            </resources>
            "##,
        )
        .unwrap();

        let xml = r##"
        <vector xmlns:android="http://schemas.android.com/apk/res/android"
            android:viewportWidth="24"
            android:viewportHeight="24">
            <path
                android:pathData="M0,0h24v24h-24z"
                android:fillColor="@color/ic_launcher_background" />
        </vector>
        "##;
        let xml_file = drawable_dir.join("ic_test.xml");
        fs::write(&xml_file, xml).unwrap();

        let day_resolver = ResourceResolver::from_paths(&xml_file, &[], false);
        assert_eq!(
            day_resolver.resolve("@color/ic_launcher_background"),
            "#6750A4"
        );
        let drawable: AndroidVectorDrawable = from_str(xml).unwrap();
        let day_svg = drawable_to_svg(&drawable, &day_resolver);
        assert!(day_svg.contains(r##"fill="#6750A4""##));

        let night_resolver = ResourceResolver::from_paths(&xml_file, &[], true);
        assert_eq!(
            night_resolver.resolve("@color/ic_launcher_background"),
            "#D0BCFF"
        );

        let _ = fs::remove_dir_all(&base_dir);
    }

    #[test]
    fn test_tint_and_alpha_compositing() {
        let mut pixmap = tiny_skia::Pixmap::new(1, 1).unwrap();
        pixmap.pixels_mut()[0] =
            tiny_skia::PremultipliedColorU8::from_rgba(255, 255, 255, 255).unwrap();

        apply_tint_and_alpha(&mut pixmap, Some((0, 128, 255, 255)), "src_in", 0.5);

        let px = pixmap.pixels()[0];
        assert_eq!(px.alpha(), 128);
        assert_eq!(px.red(), 0);
        assert_eq!(px.green(), 64);
        assert_eq!(px.blue(), 128);
    }

    #[test]
    fn test_multiply_tint_preserves_transparency() {
        let mut pixmap = tiny_skia::Pixmap::new(2, 1).unwrap();
        // Opaque white pixel + fully transparent pixel
        pixmap.pixels_mut()[0] =
            tiny_skia::PremultipliedColorU8::from_rgba(255, 255, 255, 255).unwrap();
        pixmap.pixels_mut()[1] = tiny_skia::PremultipliedColorU8::from_rgba(0, 0, 0, 0).unwrap();

        apply_tint_and_alpha(&mut pixmap, Some((128, 64, 255, 255)), "multiply", 1.0);

        let px0 = pixmap.pixels()[0];
        assert_eq!(
            (px0.red(), px0.green(), px0.blue(), px0.alpha()),
            (128, 64, 255, 255)
        );

        let px1 = pixmap.pixels()[1];
        assert_eq!(
            (px1.red(), px1.green(), px1.blue(), px1.alpha()),
            (0, 0, 0, 0)
        );
    }
}
