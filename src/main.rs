use clap::Parser;
use quick_xml::de::from_str;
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

    /// Override root tint color (e.g. "#FF0000", "#80FFFFFF", or "@color/primary")
    #[arg(short, long)]
    tint: Option<String>,

    /// Additional Android res/ or values/ directories for @color/ resolution (auto-detected by default)
    #[arg(long = "res", value_name = "DIR")]
    res_dirs: Vec<PathBuf>,

    /// Overlay dark-mode colors from values-night/ when resolving @color/ references
    #[arg(long)]
    night: bool,

    /// Positional arguments: [INPUT] [OUTPUT]
    #[arg(value_name = "ARGS")]
    positional: Vec<PathBuf>,
}

fn default_alpha() -> f32 {
    1.0
}

#[derive(Debug, Deserialize)]
struct GradientStop {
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
    items: Vec<GradientStop>,
}

#[derive(Debug, Deserialize)]
struct AaptAttr {
    #[serde(rename = "@name", default)]
    name: String,
    #[serde(rename = "gradient", default)]
    gradient: Option<Gradient>,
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

    // Embedded <aapt:attr> elements (e.g. gradients for fillColor or strokeColor)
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

#[derive(Debug, Deserialize)]
struct ColorResourceItem {
    #[serde(rename = "@name", default)]
    name: String,
    #[serde(rename = "$text", default)]
    value: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename = "resources")]
struct AndroidResources {
    #[serde(rename = "color", default)]
    colors: Vec<ColorResourceItem>,
}

/// Holds resolved Android color resources (`@color/<name>` -> `#RRGGBB` / `#AARRGGBB`)
#[derive(Debug, Default, Clone)]
pub struct ResourceResolver {
    colors: HashMap<String, String>,
}

impl ResourceResolver {
    /// Load all `<color name="...">` definitions from a `colors.xml` (or any values XML) file
    pub fn load_xml_file(&mut self, xml_path: &Path) -> Result<usize, String> {
        let content = fs::read_to_string(xml_path)
            .map_err(|e| format!("Failed to read resource '{}': {}", xml_path.display(), e))?;
        self.load_xml_str(&content)
            .map_err(|e| format!("Failed to parse resource '{}': {}", xml_path.display(), e))
    }

    /// Parse `<resources><color name="...">...</color></resources>` from XML text
    pub fn load_xml_str(&mut self, xml_content: &str) -> Result<usize, String> {
        let parsed: AndroidResources =
            from_str(xml_content).map_err(|e| format!("Invalid resources XML: {}", e))?;

        let mut count = 0;
        for item in parsed.colors {
            let name = item.name.trim();
            let val = item.value.trim();
            if !name.is_empty() && !val.is_empty() {
                self.colors.insert(name.to_string(), val.to_string());
                count += 1;
            }
        }
        Ok(count)
    }

    /// Load all `.xml` files inside a `values` directory (e.g. `res/values` or `res/values-night`)
    pub fn load_values_dir(&mut self, values_dir: &Path) {
        if let Ok(entries) = fs::read_dir(values_dir) {
            let mut files: Vec<PathBuf> = entries
                .filter_map(|e| e.ok().map(|entry| entry.path()))
                .filter(|p| {
                    p.is_file()
                        && p.extension()
                            .map(|ext| ext.eq_ignore_ascii_case("xml"))
                            .unwrap_or(false)
                })
                .collect();
            files.sort();
            for file in files {
                let _ = self.load_xml_file(&file);
            }
        }
    }

    /// Load a `res/` directory (or direct `values/` directory), optionally overlaying `values-night`
    pub fn load_res_dir(&mut self, dir: &Path, night: bool) {
        if !dir.exists() || !dir.is_dir() {
            return;
        }

        let dir_name = dir
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default();

        if dir_name.starts_with("values") {
            self.load_values_dir(dir);
            return;
        }

        // Load base `res/values/` first
        let base_values = dir.join("values");
        if base_values.is_dir() {
            self.load_values_dir(&base_values);
        }

        // Optionally overlay `res/values-night/`
        if night {
            let night_values = dir.join("values-night");
            if night_values.is_dir() {
                self.load_values_dir(&night_values);
            }
        }
    }

    /// Auto-discover the nearest ancestor `res/` folder from `input_path`, plus any explicit `--res` dirs
    pub fn auto_discover(input_path: &Path, extra_res_dirs: &[PathBuf], night: bool) -> Self {
        let mut resolver = Self::default();
        let mut discovered_roots: Vec<PathBuf> = Vec::new();

        // Walk up ancestors from the input path to find an Android `res` directory
        let start_dir = if input_path.is_dir() {
            Some(input_path.to_path_buf())
        } else {
            input_path.parent().map(|p| p.to_path_buf())
        };

        if let Some(mut current) = start_dir {
            // Canonicalize if possible so relative paths like `./ic_icon.xml` can inspect parent dirs
            if let Ok(canon) = fs::canonicalize(&current) {
                current = canon;
            }
            loop {
                if current
                    .file_name()
                    .and_then(|n| n.to_str())
                    .map(|n| n == "res")
                    .unwrap_or(false)
                {
                    discovered_roots.push(current);
                    break;
                }
                if !current.pop() {
                    break;
                }
            }
        }

        for extra in extra_res_dirs {
            if !discovered_roots.contains(extra) {
                discovered_roots.push(extra.clone());
            }
        }

        for root in &discovered_roots {
            resolver.load_res_dir(root, night);
        }

        resolver
    }

    /// Resolve `@color/<name>` (including chained `@color/` aliases) to its final color string
    pub fn resolve_color<'a>(&'a self, raw: &'a str) -> &'a str {
        let mut current = raw.trim();
        let mut visited = HashSet::new();

        while let Some(token) = current.strip_prefix("@color/") {
            if !visited.insert(token) {
                break; // Cycle protection
            }
            match self.colors.get(token) {
                Some(next) => current = next.trim(),
                None => break,
            }
        }

        current
    }

    pub fn len(&self) -> usize {
        self.colors.len()
    }
}

/// Convert Android color format (#AARRGGBB or #ARGB) to SVG (hex_color, optional_opacity)
fn convert_color(android_color: &str, resolver: &ResourceResolver) -> (String, Option<f32>) {
    let trimmed = resolver.resolve_color(android_color);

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
fn parse_hex_rgba(color: &str, resolver: &ResourceResolver) -> Option<(u8, u8, u8, u8)> {
    let resolved = resolver.resolve_color(color);
    let hex = resolved.strip_prefix('#')?;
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

/// Write a single SVG gradient <stop> element
fn write_gradient_stop(defs: &mut String, offset: f64, color: &str, resolver: &ResourceResolver) {
    let (hex, alpha) = convert_color(color, resolver);
    if hex.is_empty() {
        return;
    }
    write!(defs, r#"<stop offset="{:.4}" stop-color="{}""#, offset, hex).unwrap();
    if let Some(op) = alpha {
        if (op - 1.0).abs() > f32::EPSILON {
            write!(defs, r#" stop-opacity="{:.4}""#, op).unwrap();
        }
    }
    defs.push_str("/>");
}

/// Serialize an Android <gradient> into <defs> and return its SVG ID (e.g. "grad_1")
fn write_svg_gradient(
    defs: &mut String,
    gradient: &Gradient,
    grad_counter: &mut usize,
    resolver: &ResourceResolver,
) -> String {
    *grad_counter += 1;
    let grad_id = format!("grad_{}", *grad_counter);

    let spread_method = match gradient.tile_mode.as_str() {
        "repeat" => Some("repeat"),
        "mirror" => Some("reflect"),
        "clamp" => Some("pad"),
        _ => None,
    };

    let is_radial = gradient.gradient_type == "radial";

    if is_radial {
        write!(
            defs,
            r#"<radialGradient id="{}" gradientUnits="userSpaceOnUse" cx="{}" cy="{}" r="{}""#,
            grad_id, gradient.center_x, gradient.center_y, gradient.gradient_radius
        )
        .unwrap();
    } else {
        write!(
            defs,
            r#"<linearGradient id="{}" gradientUnits="userSpaceOnUse" x1="{}" y1="{}" x2="{}" y2="{}""#,
            grad_id, gradient.start_x, gradient.start_y, gradient.end_x, gradient.end_y
        )
        .unwrap();
    }

    if let Some(spread) = spread_method {
        write!(defs, r#" spreadMethod="{}""#, spread).unwrap();
    }
    defs.push('>');

    if !gradient.items.is_empty() {
        for stop in &gradient.items {
            write_gradient_stop(defs, stop.offset, &stop.color, resolver);
        }
    } else if !gradient.center_color.is_empty() {
        write_gradient_stop(defs, 0.0, &gradient.start_color, resolver);
        write_gradient_stop(defs, 0.5, &gradient.center_color, resolver);
        write_gradient_stop(defs, 1.0, &gradient.end_color, resolver);
    } else {
        write_gradient_stop(defs, 0.0, &gradient.start_color, resolver);
        write_gradient_stop(defs, 1.0, &gradient.end_color, resolver);
    }

    if is_radial {
        defs.push_str("</radialGradient>");
    } else {
        defs.push_str("</linearGradient>");
    }

    grad_id
}

/// Find any <aapt:attr name="..."> gradient targeting `android:fillColor` or `android:strokeColor`
fn find_gradient_for_attr<'a>(path: &'a VectorPath, attr_suffix: &str) -> Option<&'a Gradient> {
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
    resolver: &ResourceResolver,
) {
    write!(svg, r#"<path d="{}""#, path.path_data).unwrap();

    // Fill: check <aapt:attr name="android:fillColor"><gradient> first, then android:fillColor
    if let Some(grad) = find_gradient_for_attr(path, "fillColor") {
        let grad_id = write_svg_gradient(defs, grad, grad_counter, resolver);
        write!(svg, r#" fill="url(#{})""#, grad_id).unwrap();
        if let Some(opacity) = combine_opacity(None, path.fill_alpha) {
            write!(svg, r#" fill-opacity="{:.4}""#, opacity).unwrap();
        }
    } else {
        let (fill_color, fill_hex_alpha) = convert_color(&path.fill_color, resolver);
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

    // Stroke: check <aapt:attr name="android:strokeColor"><gradient> first, then android:strokeColor
    let stroke_grad = find_gradient_for_attr(path, "strokeColor");
    let (stroke_color, stroke_hex_alpha) = convert_color(&path.stroke_color, resolver);

    if path.stroke_width > 0.0 && (stroke_grad.is_some() || !stroke_color.is_empty()) {
        if let Some(grad) = stroke_grad {
            let grad_id = write_svg_gradient(defs, grad, grad_counter, resolver);
            write!(svg, r#" stroke="url(#{})""#, grad_id).unwrap();
            if let Some(opacity) = combine_opacity(None, path.stroke_alpha) {
                write!(svg, r#" stroke-opacity="{:.4}""#, opacity).unwrap();
            }
        } else {
            write!(svg, r#" stroke="{}""#, stroke_color).unwrap();
            if let Some(opacity) = combine_opacity(stroke_hex_alpha, path.stroke_alpha) {
                write!(svg, r#" stroke-opacity="{:.4}""#, opacity).unwrap();
            }
        }

        write!(svg, r#" stroke-width="{}""#, path.stroke_width).unwrap();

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

/// Convert parsed AndroidVectorDrawable into an SVG document string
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

/// Convert a single XML file to a PNG file, returning an error message on failure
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

    let effective_tint_str = tint_override.unwrap_or(drawable.tint.as_str());
    let parsed_tint = parse_hex_rgba(effective_tint_str, resolver);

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

    let resolver = ResourceResolver::auto_discover(&input_path, &args.res_dirs, args.night);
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

        if let Err(err) = convert_file(&input_path, &output_path, args.size, tint_override, &resolver)
        {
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
        let resolver = ResourceResolver::default();

        // 8-digit #AARRGGBB -> #RRGGBB + alpha
        let (hex, alpha) = convert_color("#80FF0000", &resolver);
        assert_eq!(hex, "#FF0000");
        assert!((alpha.unwrap() - (128.0 / 255.0)).abs() < 1e-4);

        // 4-digit #ARGB -> #RGB + alpha
        let (hex, alpha) = convert_color("#8F0A", &resolver);
        assert_eq!(hex, "#F0A");
        assert!((alpha.unwrap() - (8.0 / 15.0)).abs() < 1e-4);

        // 6-digit #RRGGBB -> unchanged, no separate opacity
        let (hex, alpha) = convert_color("#00FF00", &resolver);
        assert_eq!(hex, "#00FF00");
        assert!(alpha.is_none());
    }

    #[test]
    fn test_color_resource_resolution_and_aliases() {
        let mut resolver = ResourceResolver::default();
        resolver
            .load_xml_str(
                r##"<?xml version="1.0" encoding="utf-8"?>
                <resources>
                    <color name="md_theme_light_primary">#6750A4</color>
                    <color name="brand_accent">@color/md_theme_light_primary</color>
                    <color name="translucent_accent">#806750A4</color>
                    <color name="loop_a">@color/loop_b</color>
                    <color name="loop_b">@color/loop_a</color>
                </resources>"##,
            )
            .unwrap();

        assert_eq!(resolver.resolve_color("@color/brand_accent"), "#6750A4");

        let (hex, alpha) = convert_color("@color/translucent_accent", &resolver);
        assert_eq!(hex, "#6750A4");
        assert!((alpha.unwrap() - (128.0 / 255.0)).abs() < 1e-4);

        // Cycle protection terminates cleanly without hanging
        assert_eq!(resolver.resolve_color("@color/loop_a"), "@color/loop_a");
    }

    #[test]
    fn test_auto_discover_res_folder() {
        let base = std::env::temp_dir().join(format!("xml2png_res_test_{}", std::process::id()));
        let drawable_dir = base.join("app/src/main/res/drawable-anydpi-v26");
        let values_dir = base.join("app/src/main/res/values");
        let values_night_dir = base.join("app/src/main/res/values-night");

        fs::create_dir_all(&drawable_dir).unwrap();
        fs::create_dir_all(&values_dir).unwrap();
        fs::create_dir_all(&values_night_dir).unwrap();

        fs::write(
            values_dir.join("colors.xml"),
            r##"<resources><color name="ic_launcher_background">#FFFFFF</color></resources>"##,
        )
        .unwrap();
        fs::write(
            values_night_dir.join("colors.xml"),
            r##"<resources><color name="ic_launcher_background">#121212</color></resources>"##,
        )
        .unwrap();

        let icon_path = drawable_dir.join("ic_launcher.xml");
        fs::write(&icon_path, "<vector/>").unwrap();

        // Day palette
        let day_resolver = ResourceResolver::auto_discover(&icon_path, &[], false);
        assert_eq!(
            day_resolver.resolve_color("@color/ic_launcher_background"),
            "#FFFFFF"
        );

        // Night palette
        let night_resolver = ResourceResolver::auto_discover(&icon_path, &[], true);
        assert_eq!(
            night_resolver.resolve_color("@color/ic_launcher_background"),
            "#121212"
        );

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn test_parse_hex_rgba() {
        let resolver = ResourceResolver::default();
        assert_eq!(parse_hex_rgba("#FF00AA", &resolver), Some((255, 0, 170, 255)));
        assert_eq!(parse_hex_rgba("#80FF00AA", &resolver), Some((255, 0, 170, 128)));
        assert_eq!(parse_hex_rgba("#F0A", &resolver), Some((255, 0, 170, 255)));
        assert_eq!(parse_hex_rgba("#8F0A", &resolver), Some((255, 0, 170, 136)));
        assert_eq!(parse_hex_rgba("?attr/colorControlNormal", &resolver), None);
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
            scale_y: 0.5,
            rotation: 45.0,
            pivot_x: 12.0,
            pivot_y: 12.0,
            clip_paths: vec![],
            paths: vec![],
            groups: vec![],
        };
        let attr = build_group_transform(&transformed).unwrap();
        assert_eq!(
            attr,
            "translate(22.0000, 32.0000) rotate(45.0000) scale(2.0000, 0.5000) translate(-12.0000, -12.0000)"
        );
    }

    #[test]
    fn test_drawable_to_svg_generation() {
        let mut resolver = ResourceResolver::default();
        resolver
            .load_xml_str(r##"<resources><color name="accent">#80FF0000</color></resources>"##)
            .unwrap();

        let xml = r##"<?xml version="1.0" encoding="utf-8"?>
        <vector xmlns:android="http://schemas.android.com/apk/res/android"
            android:viewportWidth="24"
            android:viewportHeight="24">
            <group
                android:translateX="2"
                android:translateY="4">
                <clip-path android:pathData="M0,0 L24,0 L24,24 L0,24 Z"/>
                <path
                    android:pathData="M4,4 L20,20"
                    android:fillColor="@color/accent"
                    android:fillType="evenOdd"
                    android:strokeColor="#00FF00"
                    android:strokeWidth="2"
                    android:strokeLineCap="round"
                    android:strokeLineJoin="bevel"/>
            </group>
        </vector>"##;

        let drawable: AndroidVectorDrawable = from_str(xml).unwrap();
        let svg = drawable_to_svg(&drawable, &resolver);

        assert!(svg.contains(r#"viewBox="0 0 24.0 24.0""#));
        assert!(svg.contains(r#"<defs><clipPath id="clip_1"><path d="M0,0 L24,0 L24,24 L0,24 Z"/></clipPath></defs>"#));
        assert!(svg.contains(r#"<g transform="translate(2.0000, 4.0000)">"#));
        assert!(svg.contains(r#"<g clip-path="url(#clip_1)">"#));
        assert!(svg.contains(r##"fill="#FF0000""##));
        assert!(svg.contains(r#"fill-opacity="0.5020""#));
        assert!(svg.contains(r#"fill-rule="evenodd""#));
        assert!(svg.contains(r##"stroke="#00FF00""##));
        assert!(svg.contains(r#"stroke-width="2""#));
        assert!(svg.contains(r#"stroke-linecap="round""#));
        assert!(svg.contains(r#"stroke-linejoin="bevel""#));
    }

    #[test]
    fn test_linear_and_radial_gradient_fills() {
        let mut resolver = ResourceResolver::default();
        resolver
            .load_xml_str(r##"<resources><color name="grad_start">#FF0000</color></resources>"##)
            .unwrap();

        let xml = r##"<?xml version="1.0" encoding="utf-8"?>
        <vector xmlns:android="http://schemas.android.com/apk/res/android"
            xmlns:aapt="http://schemas.android.com/aapt"
            android:viewportWidth="24"
            android:viewportHeight="24">
            <path android:pathData="M0,0 L24,0 L24,12 L0,12 Z">
                <aapt:attr name="android:fillColor">
                    <gradient
                        android:type="linear"
                        android:startX="0"
                        android:startY="0"
                        android:endX="24"
                        android:endY="12"
                        android:tileMode="mirror">
                        <item android:offset="0.0" android:color="@color/grad_start"/>
                        <item android:offset="1.0" android:color="#800000FF"/>
                    </gradient>
                </aapt:attr>
            </path>
            <path android:pathData="M0,12 L24,12 L24,24 L0,24 Z">
                <aapt:attr name="android:fillColor">
                    <gradient
                        android:type="radial"
                        android:centerX="12"
                        android:centerY="18"
                        android:gradientRadius="10"
                        android:startColor="#00FF00"
                        android:endColor="#FFFF00"/>
                </aapt:attr>
            </path>
        </vector>"##;

        let drawable: AndroidVectorDrawable = from_str(xml).unwrap();
        let svg = drawable_to_svg(&drawable, &resolver);

        assert!(svg.contains(r#"<linearGradient id="grad_1" gradientUnits="userSpaceOnUse" x1="0" y1="0" x2="24" y2="12" spreadMethod="reflect">"#));
        assert!(svg.contains(r##"<stop offset="0.0000" stop-color="#FF0000"/>"##));
        assert!(svg.contains(r##"<stop offset="1.0000" stop-color="#0000FF" stop-opacity="0.5020"/>"##));
        assert!(svg.contains(r#"fill="url(#grad_1)""#));

        assert!(svg.contains(r#"<radialGradient id="grad_2" gradientUnits="userSpaceOnUse" cx="12" cy="18" r="10">"#));
        assert!(svg.contains(r##"<stop offset="0.0000" stop-color="#00FF00"/>"##));
        assert!(svg.contains(r##"<stop offset="1.0000" stop-color="#FFFF00"/>"##));
        assert!(svg.contains(r#"fill="url(#grad_2)""#));

        let options = usvg::Options::default();
        let tree = usvg::Tree::from_str(&svg, &options).expect("SVG with gradients should parse");
        let mut pixmap = tiny_skia::Pixmap::new(24, 24).unwrap();
        resvg::render(&tree, tiny_skia::Transform::identity(), &mut pixmap.as_mut());
    }

    #[test]
    fn test_tint_and_alpha_compositing() {
        let mut pixmap = tiny_skia::Pixmap::new(2, 2).unwrap();
        pixmap.fill(tiny_skia::Color::WHITE);

        apply_tint_and_alpha(&mut pixmap, Some((0, 0, 255, 255)), "src_in", 0.5);

        let px = pixmap.pixel(0, 0).unwrap();
        assert_eq!(px.alpha(), 128);
        assert_eq!(px.red(), 0);
        assert_eq!(px.green(), 0);
        assert_eq!(px.blue(), 128);
    }
}
