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
    #[allow(dead_code)]
    fill_type: String,
}

#[derive(Debug, Deserialize)]
struct Group {
    #[serde(rename = "path", default)]
    paths: Vec<VectorPath>,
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

/// Convert Android color format (#AARRGGBB) to SVG color format (#RRGGBB)
fn convert_color(android_color: &str) -> String {
    if android_color.len() == 9 && android_color.starts_with('#') {
        format!("#{}", &android_color[3..])
    } else {
        android_color.to_string()
    }
}

fn main() {
    let args = Args::parse();

    // Match Go's fallback behavior: check flags first, then positional args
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

    // Create SVG string
    let mut svg = String::new();
    write!(
        &mut svg,
        r#"<svg viewBox="0 0 {:.1} {:.1}" xmlns="http://w3.org">"#,
        drawable.width, drawable.height
    )
    .unwrap();

    for path in &drawable.paths {
        let fill_color = convert_color(&path.fill_color);
        write!(
            &mut svg,
            r#"<path d="{}" fill="{}"/>"#,
            path.path_data, fill_color
        )
        .unwrap();
    }

    for group in &drawable.groups {
        svg.push_str("<g>");
        for path in &group.paths {
            let fill_color = convert_color(&path.fill_color);
            write!(
                &mut svg,
                r#"<path d="{}" fill="{}"/>"#,
                path.path_data, fill_color
            )
            .unwrap();
        }
        svg.push_str("</g>");
    }

    svg.push_str("</svg>");

    // Save intermediate SVG
    let svg_filename = output_path.with_extension("svg");
    fs::write(&svg_filename, &svg).expect("Failed to write intermediate SVG file");

    // Render SVG to PNG
    svg2png(&svg_filename, &output_path);
}

fn svg2png(svg_file: &Path, out_file: &Path) {
    let (w, h) = (512, 512);

    let svg_data = fs::read(svg_file).expect("Failed to read SVG file");
    let options = usvg::Options::default();
    let tree = usvg::Tree::from_data(&svg_data, &options).expect("Failed to parse SVG");

    let mut pixmap = tiny_skia::Pixmap::new(w, h).expect("Failed to create pixel buffer");

    // Scale the SVG viewBox to fit the 512x512 target canvas
    let sx = w as f32 / tree.size().width();
    let sy = h as f32 / tree.size().height();
    let transform = tiny_skia::Transform::from_scale(sx, sy);

    resvg::render(&tree, transform, &mut pixmap.as_mut());

    pixmap.save_png(out_file).expect("Failed to save PNG file");
}
