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

mod cli;
mod resources;
mod svg;
mod tint;

use clap::Parser;
use cli::Args;
use quick_xml::de::from_str;
use rayon::prelude::*;
use resources::ResourceResolver;
use resvg::{tiny_skia, usvg};
use std::fs;
use std::path::{Path, PathBuf};
use std::process;
use std::sync::atomic::{AtomicUsize, Ordering};
use svg::{drawable_to_svg, AndroidVectorDrawable};
use tint::{apply_tint_and_alpha, resolve_tint};

fn fit_transform(tree_width: f32, tree_height: f32, target_size: u32) -> tiny_skia::Transform {
    let target = target_size as f32;
    let scale = (target / tree_width).min(target / tree_height);
    let tx = (target - tree_width * scale) * 0.5;
    let ty = (target - tree_height * scale) * 0.5;

    tiny_skia::Transform::from_scale(scale, scale).post_translate(tx, ty)
}

fn convert_file(
    input_path: &Path,
    output_path: &Path,
    size: u32,
    tint_override: Option<(u8, u8, u8, u8)>,
    resolver: &ResourceResolver,
    usvg_options: &usvg::Options,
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

    let parsed_tint = match tint_override {
        Some(rgba) => Some(rgba),
        None => resolve_tint(drawable.tint.as_str(), resolver)?,
    };

    let svg = drawable_to_svg(&drawable, resolver);

    if let Some(parent) = output_path.parent() {
        if !parent.as_os_str().is_empty() && !parent.exists() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Failed to create directory '{}': {}", parent.display(), e))?;
        }
    }

    let tree = usvg::Tree::from_str(&svg, usvg_options)
        .map_err(|e| format!("Failed to parse SVG for '{}': {}", input_path.display(), e))?;

    let mut pixmap = tiny_skia::Pixmap::new(size, size)
        .ok_or_else(|| format!("Failed to allocate {}x{} pixel buffer", size, size))?;

    let transform = fit_transform(tree.size().width(), tree.size().height(), size);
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
            eprintln!("Missing input file or directory name (android xml vector drawable).");
            process::exit(11);
        }
    };

    let output_arg = args.output_flag.or_else(|| args.positional.get(1).cloned());

    if !input_path.exists() {
        eprintln!(
            "Error opening path: '{}' does not exist",
            input_path.display()
        );
        process::exit(22);
    }

    let resolver = ResourceResolver::from_paths(&input_path, &args.res_dirs, args.night);

    let tint_override = match args.tint.as_deref() {
        Some(raw_tint) => match resolve_tint(raw_tint, &resolver) {
            Ok(parsed) => parsed,
            Err(err) => {
                eprintln!("{}", err);
                process::exit(22);
            }
        },
        None => None,
    };

    let usvg_options = usvg::Options::default();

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

            match convert_file(
                xml_path,
                &target_png,
                args.size,
                tint_override,
                &resolver,
                &usvg_options,
            ) {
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
            &usvg_options,
        ) {
            eprintln!("{}", err);
            process::exit(22);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_aspect_ratio_fit_transform() {
        let square = fit_transform(24.0, 24.0, 48);
        assert_eq!(
            (square.sx, square.sy, square.tx, square.ty),
            (2.0, 2.0, 0.0, 0.0)
        );

        let wide = fit_transform(48.0, 24.0, 48);
        assert_eq!((wide.sx, wide.sy, wide.tx, wide.ty), (1.0, 1.0, 0.0, 12.0));

        let tall = fit_transform(24.0, 48.0, 48);
        assert_eq!((tall.sx, tall.sy, tall.tx, tall.ty), (1.0, 1.0, 12.0, 0.0));
    }
}
