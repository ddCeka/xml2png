use clap::Parser;
use quick_xml::de::from_str;
use resvg::{tiny_skia, usvg};
use serde::Deserialize;
use std::fmt::Write as FmtWrite;
use std::fs;
use std::path::{Path, PathBuf};
use std::process;

#[derive(Parser, Debug)]
#[command(about = "Convert Android Vector Drawable XML to PNG")]
struct Args {
    /// Input android vector xml file (flag)
    #[arg(long = "input")]
    input_flag: Option<PathBuf>,

    /// Output png file (flag)
    #[arg(long = "output")]
    output_flag: Option<PathBuf>,

    /// Output width and height in pixels
    #[arg(short, long, default_value_t = 512, value_parser = clap::value_parser!(u32).range(1..))]
    size: u32,

    /// Positional arguments: [INPUT] [OUTPUT]
    #[arg(value_name = "ARGS")]
    positional: Vec<PathBuf>,
}

#[derive(Debug, Deserialize)]
struct VectorPath {
    #[serde(rename = "@pathData", default)]
    path_data: String,
    #[serde(rename = "@fillColor", default)]
    fill_color: String,
    #[serde(rename = "@fillType", default)]
    fill_type: String,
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
            // #AARRGGBB -> (#RRGGBB, AA / 255.0)
            if let Ok(alpha) = u8::from_str_radix(&trimmed[1..3], 16) {
                let rgb = format!("#{}", &trimmed[3..]);
                let opacity = (alpha as f32) / 255.0;
                return (rgb, Some(opacity));
            }
        } else if trimmed.len() == 5 {
            // #ARGB -> (#RGB, A / 15.0)
            if let Ok(alpha) = u8::from_str_radix(&trimmed[1..2], 16) {
                let rgb = format!("#{}", &trimmed[2..]);
                let opacity = (alpha as f32) / 15.0;
                return (rgb, Some(opacity));
            }
        }
    }

    (trimmed.to_string(), None)
}

/// Render a single VectorPath into an SVG <path> element
fn write_svg_path(svg: &mut String, path: &VectorPath) {
    let (fill_color, fill_opacity) = convert_color(&path.fill_color);

    write!(svg, r#"<path d="{}""#, path.path_data).unwrap();

    if !fill_color.is_empty() {
        write!(svg, r#" fill="{}""#, fill_color).unwrap();
    }

    if let Some(opacity) = fill_opacity {
        if (opacity - 1.0).abs() > f32::EPSILON {
            write!(svg, r#" fill-opacity="{:.4}""#, opacity).unwrap();
        }
    }

    match path.fill_type.as_str() {
        "evenOdd" => svg.push_str(r#" fill-rule="evenodd""#),
        "nonZero" => svg.push_str(r#" fill-rule="nonzero""#),
        _ => {}
    }

    svg.push_str("/>");
}

/// Build an SVG transform attribute string following Android's transform order:
/// translate(tx + px, ty + py) -> rotate(rotation) -> scale(sx, sy) -> translate(-px, -py)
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

/// Recursively render a <group> and any nested child <group> elements
fn write_svg_group(svg: &mut String, group: &Group) {
    match build_group_transform(group) {
        Some(transform) => write!(svg, r#"<g transform="{}">"#, transform).unwrap(),
        None => svg.push_str("<g>"),
    }

    for path in &group.paths {
        write_svg_path(svg, path);
    }

    for child_group in &group.groups {
        write_svg_group(svg, child_group);
    }

    svg.push_str("</g>");
}

fn main() {
    let args = Args::parse();

    let input_file = args
        .input_flag
        .or_else(|| args.positional.first().cloned());

    let input_path = match input_file {
        Some(path) if !path.as_os_str().is_empty() => path,
        _ => {
            println!("Missing input file name (android xml vector drawable).");
            process::exit(11);
        }
    };

    let output_path = args
        .output_flag
        .or_else(|| args.positional.get(1).cloned())
        .unwrap_or_else(|| input_path.with_extension("png"));

    // Load Android Vector Drawable XML
    let xml_content = match fs::read_to_string(&input_path) {
        Ok(content) => content,
        Err(err) => {
            println!("Error opening file: {}", err);
            process::exit(22);
        }
    };

    let drawable: AndroidVectorDrawable =
        from_str(&xml_content).expect("Failed to parse Android Vector XML");

    // Build SVG string in memory
    let mut svg = String::new();
    write!(
        &mut svg,
        r#"<svg viewBox="0 0 {:.1} {:.1}" xmlns="http://w3.org">"#,
        drawable.width, drawable.height
    )
    .unwrap();

    for path in &drawable.paths {
        write_svg_path(&mut svg, path);
    }

    for group in &drawable.groups {
        write_svg_group(&mut svg, group);
    }

    svg.push_str("</svg>");

    // Render directly from memory to PNG at the requested resolution
    svg_str_to_png(&svg, &output_path, args.size);
}

fn svg_str_to_png(svg_str: &str, out_file: &Path, size: u32) {
    let options = usvg::Options::default();
    let tree = usvg::Tree::from_str(svg_str, &options).expect("Failed to parse SVG");

    let mut pixmap = tiny_skia::Pixmap::new(size, size).expect("Failed to create pixel buffer");

    // Scale the SVG viewBox to fit the target canvas
    let sx = size as f32 / tree.size().width();
    let sy = size as f32 / tree.size().height();
    let transform = tiny_skia::Transform::from_scale(sx, sy);

    resvg::render(&tree, transform, &mut pixmap.as_mut());

    pixmap.save_png(out_file).expect("Failed to save PNG file");
}
