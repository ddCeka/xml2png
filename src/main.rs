use clap::Parser;
use quick_xml::de::from_str;
use rayon::prelude::*;
use resvg::{tiny_skia, usvg};
use serde::Deserialize;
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

    /// Override root tint color (e.g. "#FF0000" or "#80FFFFFF")
    #[arg(short, long)]
    tint: Option<String>,

    /// Positional arguments: [INPUT] [OUTPUT]
    #[arg(value_name = "ARGS")]
    positional: Vec<PathBuf>,
}

fn default_alpha() -> f32 {
    1.0
}

#[derive(Debug, Deserialize, Clone)]
struct GradientItem {
    #[serde(rename = "@color", default)]
    color: String,
    #[serde(rename = "@offset", default)]
    offset: f64,
}

#[derive(Debug, Deserialize, Clone)]
struct AndroidGradient {
    #[serde(rename = "@type", default)]
    grad_type: String,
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

#[derive(Debug, Deserialize, Clone)]
struct AaptAttr {
    #[serde(rename = "@name", default)]
    name: String,
    #[serde(rename = "gradient", default)]
    gradient: Option<AndroidGradient>,
}

#[derive(Debug, Deserialize)]
struct VectorPath {
    #[serde(rename = "@pathData", default)]
    path_data: String,

    // Fill attributes
    #[serde(rename = "@fillColor", default)]
    fill_color: String,
    #[serde(rename = "@fillAlpha", default = "default_alpha")]
    fill_alpha: f32,
    #[serde(rename = "@fillType", default)]
    fill_type: String,

    // Stroke attributes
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

    // Nested <aapt:attr> elements (e.g. <aapt:attr name="android:fillColor"><gradient .../></aapt:attr>)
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

/// Convert Android color format (#AARRGGBB or #ARGB) to SVG (hex_color, optional_opacity)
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

/// Parse an Android/SVG hex color string (#RGB, #ARGB, #RRGGBB, #AARRGGBB) into RGBA bytes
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

/// Apply Android's Porter-Duff tint modes and root alpha directly to the rendered premultiplied pixmap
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
                    out_a = sa * da + sa * (1.0 - da) + da * (1.0 - sa);
                    if out_a > 0.0 {
                        let pr = sr * sa * dr * da + sr * sa * (1.0 - da) + dr * da * (1.0 - sa);
                        let pg = sg * sa * dg * da + sg * sa * (1.0 - da) + dg * da * (1.0 - sa);
                        let pb = sb * sa * db * da + sb * sa * (1.0 - da) + db * da * (1.0 - sa);
                        dr = pr / out_a;
                        dg = pg / out_a;
                        db = pb / out_a;
                    }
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

/// Combine hex alpha channel and explicit alpha attribute (e.g. fillAlpha / strokeAlpha)
fn combine_opacity(hex_alpha: Option<f32>, attr_alpha: f32) -> Option<f32> {
    let combined = hex_alpha.unwrap_or(1.0) * attr_alpha.clamp(0.0, 1.0);
    if (combined - 1.0).abs() > f32::EPSILON {
        Some(combined)
    } else {
        None
    }
}

/// Convert Android's tileMode attribute to SVG spreadMethod
fn map_tile_mode(tile_mode: &str) -> &'static str {
    match tile_mode {
        "repeat" => "repeat",
        "mirror" => "reflect",
        _ => "pad",
    }
}

/// Write gradient <stop> elements from either <item> children or startColor/centerColor/endColor attributes
fn write_gradient_stops(defs: &mut String, grad: &AndroidGradient) {
    if !grad.items.is_empty() {
        let mut sorted_items = grad.items.clone();
        sorted_items.sort_by(|a, b| {
            a.offset
                .partial_cmp(&b.offset)
                .unwrap_or(std::cmp::Ordering::Equal)
        });

        for item in &sorted_items {
            let (hex, alpha) = convert_color(&item.color);
            if hex.is_empty() {
                continue;
            }
            write!(
                defs,
                r#"<stop offset="{:.4}" stop-color="{}""#,
                item.offset.clamp(0.0, 1.0),
                hex
            )
            .unwrap();
            if let Some(op) = alpha {
                if (op - 1.0).abs() > f32::EPSILON {
                    write!(defs, r#" stop-opacity="{:.4}""#, op).unwrap();
                }
            }
            defs.push_str("/>");
        }
    } else {
        let mut stops: Vec<(f64, &str)> = Vec::new();
        if !grad.start_color.is_empty() {
            stops.push((0.0, grad.start_color.as_str()));
        }
        if !grad.center_color.is_empty() {
            stops.push((0.5, grad.center_color.as_str()));
        }
        if !grad.end_color.is_empty() {
            stops.push((1.0, grad.end_color.as_str()));
        }

        for (offset, color_str) in stops {
            let (hex, alpha) = convert_color(color_str);
            if hex.is_empty() {
                continue;
            }
            write!(
                defs,
                r#"<stop offset="{:.4}" stop-color="{}""#,
                offset, hex
            )
            .unwrap();
            if let Some(op) = alpha {
                if (op - 1.0).abs() > f32::EPSILON {
                    write!(defs, r#" stop-opacity="{:.4}""#, op).unwrap();
                }
            }
            defs.push_str("/>");
        }
    }
}

/// Emit an SVG <linearGradient> or <radialGradient> into <defs> and return its `url(#id)` reference
fn register_svg_gradient(
    defs: &mut String,
    grad: &AndroidGradient,
    grad_counter: &mut usize,
) -> Option<String> {
    let grad_type = if grad.grad_type.is_empty() {
        "linear"
    } else {
        grad.grad_type.as_str()
    };

    // Sweep gradients are not natively supported in SVG 1.1 / usvg
    if grad_type != "linear" && grad_type != "radial" {
        return None;
    }

    *grad_counter += 1;
    let grad_id = format!("grad_{}", *grad_counter);
    let spread = map_tile_mode(&grad.tile_mode);

    if grad_type == "radial" {
        write!(
            defs,
            r#"<radialGradient id="{}" gradientUnits="userSpaceOnUse" cx="{:.4}" cy="{:.4}" r="{:.4}" spreadMethod="{}">"#,
            grad_id, grad.center_x, grad.center_y, grad.gradient_radius, spread
        )
        .unwrap();
        write_gradient_stops(defs, grad);
        defs.push_str("</radialGradient>");
    } else {
        write!(
            defs,
            r#"<linearGradient id="{}" gradientUnits="userSpaceOnUse" x1="{:.4}" y1="{:.4}" x2="{:.4}" y2="{:.4}" spreadMethod="{}">"#,
            grad_id, grad.start_x, grad.start_y, grad.end_x, grad.end_y, spread
        )
        .unwrap();
        write_gradient_stops(defs, grad);
        defs.push_str("</linearGradient>");
    }

    Some(format!("url(#{})", grad_id))
}

/// Find an <aapt:attr name="android:fillColor"> or <aapt:attr name="android:strokeColor"> gradient
fn find_aapt_gradient<'a>(path: &'a VectorPath, attr_suffix: &str) -> Option<&'a AndroidGradient> {
    path.aapt_attrs
        .iter()
        .find(|attr| attr.name == attr_suffix || attr.name.ends_with(&format!(":{}", attr_suffix)))
        .and_then(|attr| attr.gradient.as_ref())
}

/// Render a single VectorPath into an SVG <path> element with fill, stroke, and gradient attributes
fn write_svg_path(
    svg: &mut String,
    defs: &mut String,
    path: &VectorPath,
    grad_counter: &mut usize,
) {
    write!(svg, r#"<path d="{}""#, path.path_data).unwrap();

    // Fill (gradient via <aapt:attr> takes precedence over solid android:fillColor)
    if let Some(fill_grad) = find_aapt_gradient(path, "fillColor") {
        if let Some(grad_url) = register_svg_gradient(defs, fill_grad, grad_counter) {
            write!(svg, r#" fill="{}""#, grad_url).unwrap();
            if let Some(opacity) = combine_opacity(None, path.fill_alpha) {
                write!(svg, r#" fill-opacity="{:.4}""#, opacity).unwrap();
            }
        } else {
            svg.push_str(r#" fill="none""#);
        }
    } else {
        let (fill_color, fill_hex_alpha) = convert_color(&path.fill_color);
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

    // Stroke (supports both solid android:strokeColor and <aapt:attr name="android:strokeColor"> gradient)
    if path.stroke_width > 0.0 {
        let stroke_paint = if let Some(stroke_grad) = find_aapt_gradient(path, "strokeColor") {
            register_svg_gradient(defs, stroke_grad, grad_counter)
                .map(|url| (url, combine_opacity(None, path.stroke_alpha)))
        } else {
            let (stroke_color, stroke_hex_alpha) = convert_color(&path.stroke_color);
            if stroke_color.is_empty() {
                None
            } else {
                Some((
                    stroke_color,
                    combine_opacity(stroke_hex_alpha, path.stroke_alpha),
                ))
            }
        };

        if let Some((paint, opacity)) = stroke_paint {
            write!(svg, r#" stroke="{}""#, paint).unwrap();
            write!(svg, r#" stroke-width="{}""#, path.stroke_width).unwrap();

            if let Some(op) = opacity {
                write!(svg, r#" stroke-opacity="{:.4}""#, op).unwrap();
            }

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
    }

    svg.push_str("/>");
}

/// Build an SVG transform attribute string following Android's transform order
fn build_group_transform(group: &Group) -> Option<String> {
    let has_translate = group.translate_x != 0.0 || group.translate_y != 0.0;
    let has_rotation = group.rotation != 0.0;
    let has_scale = (group.scale_x - 1.0).abs() > f64::EPSILON
        || (group.scale_y - 1.0).abs() > f64::EPSILON;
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

/// Recursively render a <group> with optional <clip-path> definitions and nested child <group> elements
fn write_svg_group(
    svg: &mut String,
    defs: &mut String,
    group: &Group,
    clip_counter: &mut usize,
    grad_counter: &mut usize,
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
        write_svg_path(svg, defs, path, grad_counter);
    }

    for child_group in &group.groups {
        write_svg_group(svg, defs, child_group, clip_counter, grad_counter);
    }

    for _ in 0..active_clips {
        svg.push_str("</g>");
    }

    svg.push_str("</g>");
}

/// Convert a parsed AndroidVectorDrawable into a complete SVG string
fn drawable_to_svg(drawable: &AndroidVectorDrawable) -> String {
    let mut defs = String::new();
    let mut body = String::new();
    let mut clip_counter = 0;
    let mut grad_counter = 0;

    for path in &drawable.paths {
        write_svg_path(&mut body, &mut defs, path, &mut grad_counter);
    }

    for group in &drawable.groups {
        write_svg_group(
            &mut body,
            &mut defs,
            group,
            &mut clip_counter,
            &mut grad_counter,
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

/// Convert a single XML file to a PNG file, returning an error message on failure
fn convert_file(
    input_path: &Path,
    output_path: &Path,
    size: u32,
    tint_override: Option<&str>,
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

    let svg = drawable_to_svg(&drawable);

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

    let effective_tint_str = tint_override.unwrap_or(drawable.tint.as_str());
    let parsed_tint = parse_hex_rgba(effective_tint_str);

    apply_tint_and_alpha(&mut pixmap, parsed_tint, &drawable.tint_mode, drawable.alpha);

    pixmap
        .save_png(output_path)
        .map_err(|e| format!("Failed to save '{}': {}", output_path.display(), e))
}

/// Collect all `.xml` files inside a directory (optionally recursively)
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

    let input_file = args
        .input_flag
        .or_else(|| args.positional.first().cloned());

    let input_path = match input_file {
        Some(path) if !path.as_os_str().is_empty() => path,
        _ => {
            println!("Missing input file or directory name (android xml vector drawable).");
            process::exit(11);
        }
    };

    let output_arg = args
        .output_flag
        .or_else(|| args.positional.get(1).cloned());

    if !input_path.exists() {
        println!("Error opening path: '{}' does not exist", input_path.display());
        process::exit(22);
    }

    let tint_override = args.tint.as_deref();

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

            match convert_file(xml_path, &target_png, args.size, tint_override) {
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

        if let Err(err) = convert_file(&input_path, &output_path, args.size, tint_override) {
            eprintln!("{}", err);
            process::exit(22);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_convert_color_formats() {
        let (hex, alpha) = convert_color("#80FF0000");
        assert_eq!(hex, "#FF0000");
        assert!((alpha.unwrap() - (128.0 / 255.0)).abs() < 1e-4);

        let (hex_short, alpha_short) = convert_color("#8F00");
        assert_eq!(hex_short, "#F00");
        assert!((alpha_short.unwrap() - (8.0 / 15.0)).abs() < 1e-4);

        let (hex_rgb, alpha_rgb) = convert_color("#00FF00");
        assert_eq!(hex_rgb, "#00FF00");
        assert!(alpha_rgb.is_none());
    }

    #[test]
    fn test_parse_hex_rgba() {
        assert_eq!(parse_hex_rgba("#F00"), Some((255, 0, 0, 255)));
        assert_eq!(parse_hex_rgba("#8F00"), Some((255, 0, 0, 136)));
        assert_eq!(parse_hex_rgba("#123456"), Some((0x12, 0x34, 0x56, 255)));
        assert_eq!(
            parse_hex_rgba("#80123456"),
            Some((0x12, 0x34, 0x56, 0x80))
        );
        assert_eq!(parse_hex_rgba("?attr/colorControlNormal"), None);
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
        assert!(build_group_transform(&identity).is_none());

        let transformed = Group {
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
        assert_eq!(
            build_group_transform(&transformed).unwrap(),
            "translate(22.0000, 32.0000) rotate(45.0000) scale(2.0000, 2.0000) translate(-12.0000, -12.0000)"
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
                android:rotation="90"
                android:pivotX="12"
                android:pivotY="12">
                <clip-path android:pathData="M0,0h24v24h-24z" />
                <path
                    android:pathData="M2,2 L22,22"
                    android:fillColor="#80FF0000"
                    android:fillType="evenOdd"
                    android:strokeColor="#0000FF"
                    android:strokeWidth="2"
                    android:strokeLineCap="round"
                    android:strokeLineJoin="bevel" />
            </group>
        </vector>
        "##;

        let drawable: AndroidVectorDrawable = from_str(xml).expect("Failed to parse sample XML");
        let svg = drawable_to_svg(&drawable);

        assert!(svg.contains(r#"viewBox="0 0 24.0 24.0""#));
        assert!(svg.contains(r#"<defs><clipPath id="clip_1"><path d="M0,0h24v24h-24z"/></clipPath></defs>"#));
        assert!(svg.contains(r#"<g transform="translate(14.0000, 12.0000) rotate(90.0000) translate(-12.0000, -12.0000)">"#));
        assert!(svg.contains(r#"<g clip-path="url(#clip_1)">"#));
        assert!(svg.contains(r##"fill="#FF0000""##));
        assert!(svg.contains(r#"fill-opacity="0.5020""#));
        assert!(svg.contains(r#"fill-rule="evenodd""#));
        assert!(svg.contains(r##"stroke="#0000FF""##));
        assert!(svg.contains(r#"stroke-width="2""#));
        assert!(svg.contains(r#"stroke-linecap="round""#));
        assert!(svg.contains(r#"stroke-linejoin="bevel""#));
    }

    #[test]
    fn test_linear_and_radial_gradient_fills() {
        let xml = r##"
        <vector xmlns:android="http://schemas.android.com/apk/res/android"
            xmlns:aapt="http://schemas.android.com/aapt"
            android:viewportWidth="100"
            android:viewportHeight="100">
            <path android:pathData="M0,0h50v100h-50z">
                <aapt:attr name="android:fillColor">
                    <gradient
                        android:type="linear"
                        android:startX="0"
                        android:startY="0"
                        android:endX="50"
                        android:endY="100"
                        android:tileMode="mirror">
                        <item android:offset="0.0" android:color="#FFFF0000" />
                        <item android:offset="1.0" android:color="#800000FF" />
                    </gradient>
                </aapt:attr>
            </path>
            <path android:pathData="M50,0h50v100h-50z">
                <aapt:attr name="android:fillColor">
                    <gradient
                        android:type="radial"
                        android:centerX="75"
                        android:centerY="50"
                        android:gradientRadius="25"
                        android:startColor="#FFFFFFFF"
                        android:centerColor="#FF00FF00"
                        android:endColor="#FF000000" />
                </aapt:attr>
            </path>
        </vector>
        "##;

        let drawable: AndroidVectorDrawable = from_str(xml).expect("Failed to parse gradient XML");
        let svg = drawable_to_svg(&drawable);

        assert!(svg.contains(r#"<linearGradient id="grad_1" gradientUnits="userSpaceOnUse" x1="0.0000" y1="0.0000" x2="50.0000" y2="100.0000" spreadMethod="reflect">"#));
        assert!(svg.contains(r##"<stop offset="0.0000" stop-color="#FF0000"/>"##));
        assert!(svg.contains(r##"<stop offset="1.0000" stop-color="#0000FF" stop-opacity="0.5020"/>"##));
        assert!(svg.contains(r#"fill="url(#grad_1)""#));

        assert!(svg.contains(r#"<radialGradient id="grad_2" gradientUnits="userSpaceOnUse" cx="75.0000" cy="50.0000" r="25.0000" spreadMethod="pad">"#));
        assert!(svg.contains(r##"<stop offset="0.5000" stop-color="#00FF00"/>"##));
        assert!(svg.contains(r#"fill="url(#grad_2)""#));

        // Ensure usvg parses and renders the generated gradient SVG cleanly
        let tree = usvg::Tree::from_str(&svg, &usvg::Options::default())
            .expect("usvg failed to parse gradient SVG");
        let mut pixmap = tiny_skia::Pixmap::new(64, 64).unwrap();
        resvg::render(&tree, tiny_skia::Transform::default(), &mut pixmap.as_mut());
    }

    #[test]
    fn test_tint_and_alpha_compositing() {
        let mut pixmap = tiny_skia::Pixmap::new(1, 1).unwrap();
        pixmap.pixels_mut()[0] = tiny_skia::PremultipliedColorU8::from_rgba(255, 255, 255, 255).unwrap();

        apply_tint_and_alpha(&mut pixmap, Some((0, 128, 255, 255)), "src_in", 0.5);

        let px = pixmap.pixels()[0];
        assert_eq!(px.alpha(), 128);
        assert_eq!(px.red(), 0);
        assert_eq!(px.green(), 64);
        assert_eq!(px.blue(), 128);
    }
}
