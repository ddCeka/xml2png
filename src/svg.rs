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

/// Map Android's normalized [0, 1] trimPathStart/End/Offset to SVG pathLength="1" stroke-dasharray.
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

    svg.push_str(r#" pathLength="1""#);

    let span = raw_end - raw_start;
    if span <= f64::EPSILON {
        svg.push_str(r#" stroke-dasharray="0 1""#);
        return;
    }

    if (span - 1.0).abs() <= f64::EPSILON {
        return;
    }

    let start = (raw_start + offset).rem_euclid(1.0);
    let end = (raw_end + offset).rem_euclid(1.0);

    if start < end {
        let visible = end - start;
        write!(
            svg,
            r#" stroke-dasharray="0 {:.6} {:.6} 1""#,
            start, visible
        )
        .unwrap();
    } else {
        let gap = start - end;
        let tail = 1.0 - start;
        write!(
            svg,
            r#" stroke-dasharray="{:.6} {:.6} {:.6} 1""#,
            end, gap, tail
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
    fn test_trim_path_rendering() {
        let xml = r##"
        <vector xmlns:android="http://schemas.android.com/apk/res/android"
            android:viewportWidth="24"
            android:viewportHeight="24">
            <path
                android:pathData="M0,12L24,12"
                android:strokeColor="#FF0000"
                android:strokeWidth="2"
                android:trimPathStart="0.25"
                android:trimPathEnd="0.75"
                android:trimPathOffset="0.5" />
        </vector>
        "##;

        let drawable: AndroidVectorDrawable = from_str(xml).expect("Trim XML should parse");
        let svg = drawable_to_svg(&drawable, &ResourceResolver::default());

        assert!(svg.contains(r#"pathLength="1""#));
        assert!(svg.contains(r#"stroke-dasharray="0.250000 0.500000 0.250000 1""#));

        let tree = usvg::Tree::from_str(&svg, &usvg::Options::default());
        assert!(tree.is_ok(), "Trimmed SVG should parse cleanly in usvg");
    }
}
