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

    /// Positional arguments: [INPUT] [OUTPUT]
    #[arg(value_name = "ARGS")]
    positional: Vec<PathBuf>,
}

fn default_alpha() -> f32 {
    1.0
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

/// Combine hex alpha channel and explicit alpha attribute (e.g. fillAlpha / strokeAlpha)
fn combine_opacity(hex_alpha: Option<f32>, attr_alpha: f32) -> Option<f32> {
    let combined = hex_alpha.unwrap_or(1.0) * attr_alpha.clamp(0.0, 1.0);
    if (combined - 1.0).abs() > f32::EPSILON {
        Some(combined)
    } else {
        None
    }
}

/// Render a single VectorPath into an SVG <path> element with fill and stroke attributes
fn write_svg_path(svg: &mut String, path: &VectorPath) {
    let (fill_color, fill_hex_alpha) = convert_color(&path.fill_color);

    write!(svg, r#"<path d="{}""#, path.path_data).unwrap();

    if fill_color.is_empty() {
        svg.push_str(r#" fill="none""#);
    } else {
        write!(svg, r#" fill="{}""#, fill_color).unwrap();
        if let Some(opacity) = combine_opacity(fill_hex_alpha, path.fill_alpha) {
            write!(svg, r#" fill-opacity="{:.4}""#, opacity).unwrap();
        }
    }

    match path.fill_type.as_str() {
        "evenOdd" => svg.push_str(r#" fill-rule="evenodd""#),
        "nonZero" => svg.push_str(r#" fill-rule="nonzero""#),
        _ => {}
    }

    let (stroke_color, stroke_hex_alpha) = convert_color(&path.stroke_color);
    if !stroke_color.is_empty() && path.stroke_width > 0.0 {
        write!(svg, r#" stroke="{}""#, stroke_color).unwrap();
        write!(svg, r#" stroke-width="{}""#, path.stroke_width).unwrap();

        if let Some(opacity) = combine_opacity(stroke_hex_alpha, path.stroke_alpha) {
            write!(svg, r#" stroke-opacity="{:.4}""#, opacity).unwrap();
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
fn write_svg_group(svg: &mut String, defs: &mut String, group: &Group, clip_counter: &mut usize) {
    // Outer <g> applies the group's coordinate transform so any <clipPath> operates in the group's local space
    match build_group_transform(group) {
        Some(transform) => write!(svg, r#"<g transform="{}">"#, transform).unwrap(),
        None => svg.push_str("<g>"),
    }

    // Wrap group contents in nested <g clip-path="url(#...)"> elements for each <clip-path>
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
        write_svg_path(svg, path);
    }

    for child_group in &group.groups {
        write_svg_group(svg, defs, child_group, clip_counter);
    }

    for _ in 0..active_clips {
        svg.push_str("</g>");
    }

    svg.push_str("</g>");
}

/// Convert a single XML file to a PNG file, returning an error message on failure
fn convert_file(input_path: &Path, output_path: &Path, size: u32) -> Result<(), String> {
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

    let mut defs = String::new();
    let mut body = String::new();
    let mut clip_counter = 0;

    for path in &drawable.paths {
        write_svg_path(&mut body, path);
    }

    for group in &drawable.groups {
        write_svg_group(&mut body, &mut defs, group, &mut clip_counter);
    }

    let mut svg = String::new();
    write!(
        &mut svg,
        r#"<svg viewBox="0 0 {:.1} {:.1}" xmlns="http://w3.org">"#,
        drawable.width, drawable.height
    )
    .unwrap();

    if !defs.is_empty() {
        write!(&mut svg, "<defs>{}</defs>", defs).unwrap();
    }

    svg.push_str(&body);
    svg.push_str("</svg>");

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

            match convert_file(xml_path, &target_png, args.size) {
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

        if let Err(err) = convert_file(&input_path, &output_path, args.size) {
            eprintln!("{}", err);
            process::exit(22);
        }
    }
}
