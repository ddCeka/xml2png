// xml2png - Convert Android Vector Drawable XML files to PNG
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

use resvg::tiny_skia::Pixmap;
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

fn temp_test_dir(suffix: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("xml2png_test_{}_{}", suffix, nanos));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn sample_vector_xml() -> &'static str {
    r##"<vector xmlns:android="http://schemas.android.com/apk/res/android"
        android:width="24dp"
        android:height="24dp"
        android:viewportWidth="24.0"
        android:viewportHeight="24.0">
        <path
            android:fillColor="#FF2196F3"
            android:pathData="M12,2L2,22h20L12,2z"/>
    </vector>"##
}

#[test]
fn test_missing_input_exits_with_code_11() {
    let bin = env!("CARGO_BIN_EXE_xml2png");
    let output = Command::new(bin).output().unwrap();
    assert_eq!(output.status.code(), Some(11));
}

#[test]
fn test_nonexistent_file_exits_with_code_22() {
    let bin = env!("CARGO_BIN_EXE_xml2png");
    let output = Command::new(bin)
        .arg("does_not_exist_12345.xml")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(22));
}

#[test]
fn test_invalid_tint_flag_exits_with_code_22() {
    let bin = env!("CARGO_BIN_EXE_xml2png");
    let dir = temp_test_dir("invalid_tint");
    let xml_path = dir.join("icon.xml");
    let png_path = dir.join("icon.png");

    fs::write(&xml_path, sample_vector_xml()).unwrap();

    let output = Command::new(bin)
        .args([
            xml_path.to_str().unwrap(),
            png_path.to_str().unwrap(),
            "--tint",
            "not-a-color",
        ])
        .output()
        .unwrap();

    assert_eq!(output.status.code(), Some(22));
    assert!(!png_path.exists());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("Invalid tint color"), "stderr: {}", stderr);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_unresolved_tint_resource_exits_with_code_22() {
    let bin = env!("CARGO_BIN_EXE_xml2png");
    let dir = temp_test_dir("unresolved_tint");
    let xml_path = dir.join("icon.xml");
    let png_path = dir.join("icon.png");

    fs::write(&xml_path, sample_vector_xml()).unwrap();

    let output = Command::new(bin)
        .args([
            xml_path.to_str().unwrap(),
            png_path.to_str().unwrap(),
            "--tint",
            "@color/missing_accent",
        ])
        .output()
        .unwrap();

    assert_eq!(output.status.code(), Some(22));
    assert!(!png_path.exists());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("Unresolved tint color resource"),
        "stderr: {}",
        stderr
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_single_file_conversion_with_custom_size() {
    let bin = env!("CARGO_BIN_EXE_xml2png");
    let dir = temp_test_dir("single");
    let xml_path = dir.join("icon.xml");
    let png_path = dir.join("icon_64.png");

    fs::write(&xml_path, sample_vector_xml()).unwrap();

    let output = Command::new(bin)
        .args([
            "--input",
            xml_path.to_str().unwrap(),
            "--output",
            png_path.to_str().unwrap(),
            "--size",
            "64",
        ])
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(png_path.exists());

    let png_bytes = fs::read(&png_path).unwrap();
    assert_eq!(
        &png_bytes[0..8],
        &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]
    );

    // PNG IHDR width and height are big-endian u32 at bytes 16..20 and 20..24
    let width = u32::from_be_bytes(png_bytes[16..20].try_into().unwrap());
    let height = u32::from_be_bytes(png_bytes[20..24].try_into().unwrap());
    assert_eq!(width, 64);
    assert_eq!(height, 64);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_multiply_tint_preserves_transparent_background() {
    let bin = env!("CARGO_BIN_EXE_xml2png");
    let dir = temp_test_dir("multiply_tint");
    let xml_path = dir.join("square.xml");
    let png_path = dir.join("square.png");

    let xml = r##"<vector xmlns:android="http://schemas.android.com/apk/res/android"
        android:viewportWidth="4"
        android:viewportHeight="4"
        android:tint="#FF8040FF"
        android:tintMode="multiply">
        <path
            android:fillColor="#FFFFFFFF"
            android:pathData="M0,0h2v2h-2z"/>
    </vector>"##;

    fs::write(&xml_path, xml).unwrap();

    let output = Command::new(bin)
        .args([
            xml_path.to_str().unwrap(),
            png_path.to_str().unwrap(),
            "--size",
            "4",
        ])
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let pixmap = Pixmap::load_png(&png_path).unwrap();
    let top_left = pixmap.pixel(0, 0).unwrap();
    assert_eq!(
        (
            top_left.red(),
            top_left.green(),
            top_left.blue(),
            top_left.alpha()
        ),
        (128, 64, 255, 255)
    );

    let bottom_right = pixmap.pixel(3, 3).unwrap();
    assert_eq!(
        (
            bottom_right.red(),
            bottom_right.green(),
            bottom_right.blue(),
            bottom_right.alpha()
        ),
        (0, 0, 0, 0)
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_non_square_aspect_ratio_centered_padding() {
    let bin = env!("CARGO_BIN_EXE_xml2png");
    let dir = temp_test_dir("aspect_ratio");
    let xml_path = dir.join("wide.xml");
    let png_path = dir.join("wide.png");

    let xml = r##"<vector xmlns:android="http://schemas.android.com/apk/res/android"
        android:viewportWidth="48"
        android:viewportHeight="24">
        <path
            android:fillColor="#FFFF0000"
            android:pathData="M0,0h48v24h-48z"/>
    </vector>"##;

    fs::write(&xml_path, xml).unwrap();

    let output = Command::new(bin)
        .args([
            xml_path.to_str().unwrap(),
            png_path.to_str().unwrap(),
            "--size",
            "48",
        ])
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let pixmap = Pixmap::load_png(&png_path).unwrap();
    assert_eq!(pixmap.width(), 48);
    assert_eq!(pixmap.height(), 48);

    // Top and bottom 12-pixel margins should remain transparent
    let top_margin = pixmap.pixel(24, 6).unwrap();
    assert_eq!(top_margin.alpha(), 0);

    let bottom_margin = pixmap.pixel(24, 42).unwrap();
    assert_eq!(bottom_margin.alpha(), 0);

    // Center band (y = 12..36) should be opaque red
    let center = pixmap.pixel(24, 24).unwrap();
    assert_eq!(
        (center.red(), center.green(), center.blue(), center.alpha()),
        (255, 0, 0, 255)
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_android_builtin_colors_rendering() {
    let bin = env!("CARGO_BIN_EXE_xml2png");
    let dir = temp_test_dir("android_builtins");
    let xml_path = dir.join("builtin.xml");
    let png_path = dir.join("builtin.png");

    let xml = r##"<vector xmlns:android="http://schemas.android.com/apk/res/android"
        android:viewportWidth="4"
        android:viewportHeight="4">
        <path
            android:fillColor="@android:color/white"
            android:pathData="M0,0h2v2h-2z"/>
        <path
            android:fillColor="@android:color/transparent"
            android:pathData="M2,2h2v2h-2z"/>
    </vector>"##;

    fs::write(&xml_path, xml).unwrap();

    let output = Command::new(bin)
        .args([
            xml_path.to_str().unwrap(),
            png_path.to_str().unwrap(),
            "--size",
            "4",
            "--tint",
            "@android:color/holo_red_light",
        ])
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let pixmap = Pixmap::load_png(&png_path).unwrap();
    // @android:color/holo_red_light is #FFFF4444 (255, 68, 68, 255)
    let top_left = pixmap.pixel(0, 0).unwrap();
    assert_eq!(
        (
            top_left.red(),
            top_left.green(),
            top_left.blue(),
            top_left.alpha()
        ),
        (255, 68, 68, 255)
    );

    let bottom_right = pixmap.pixel(3, 3).unwrap();
    assert_eq!(bottom_right.alpha(), 0);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_trim_path_renders_partial_stroke() {
    let bin = env!("CARGO_BIN_EXE_xml2png");
    let dir = temp_test_dir("trim_path");
    let xml_path = dir.join("trim.xml");
    let png_path = dir.join("trim.png");

    let xml = r##"<vector xmlns:android="http://schemas.android.com/apk/res/android"
        android:viewportWidth="4"
        android:viewportHeight="4">
        <path
            android:strokeColor="#FF00FF00"
            android:strokeWidth="2"
            android:trimPathStart="0.25"
            android:trimPathEnd="0.75"
            android:trimPathOffset="0.25"
            android:pathData="M0,2.5L4,2.5"/>
    </vector>"##;

    fs::write(&xml_path, xml).unwrap();

    let output = Command::new(bin)
        .args([
            xml_path.to_str().unwrap(),
            png_path.to_str().unwrap(),
            "--size",
            "4",
        ])
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let pixmap = Pixmap::load_png(&png_path).unwrap();
    // Shifted interval is [0.5, 1.0], so left half (x = 0) is untrimmed/empty
    let left_px = pixmap.pixel(0, 2).unwrap();
    assert_eq!(left_px.alpha(), 0);

    // Right half (x = 3) should have the opaque green stroke
    let right_px = pixmap.pixel(3, 2).unwrap();
    assert_eq!(
        (
            right_px.red(),
            right_px.green(),
            right_px.blue(),
            right_px.alpha()
        ),
        (0, 255, 0, 255)
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_recursive_batch_directory_conversion() {
    let bin = env!("CARGO_BIN_EXE_xml2png");
    let dir = temp_test_dir("batch");
    let in_dir = dir.join("res");
    let nested_dir = in_dir.join("drawable-anydpi");
    let out_dir = dir.join("out");

    fs::create_dir_all(&nested_dir).unwrap();
    fs::write(in_dir.join("a.xml"), sample_vector_xml()).unwrap();
    fs::write(nested_dir.join("b.xml"), sample_vector_xml()).unwrap();

    let output = Command::new(bin)
        .args([
            in_dir.to_str().unwrap(),
            out_dir.to_str().unwrap(),
            "--recursive",
            "--size",
            "32",
        ])
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(out_dir.join("a.png").exists());
    assert!(out_dir.join("drawable-anydpi").join("b.png").exists());

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_conflicting_flag_and_positional_args_rejected() {
    let bin = env!("CARGO_BIN_EXE_xml2png");
    let output = Command::new(bin)
        .args(["--input", "a.xml", "b.xml"])
        .output()
        .unwrap();
    assert!(!output.status.success());

    let extra_positional = Command::new(bin)
        .args(["a.xml", "b.png", "c.png"])
        .output()
        .unwrap();
    assert!(!extra_positional.status.success());
}

#[test]
fn test_compact_arc_flags_trim_path_rendering() {
    let bin = env!("CARGO_BIN_EXE_xml2png");
    let dir = temp_test_dir("compact_arc");
    let xml_path = dir.join("arc.xml");
    let png_path = dir.join("arc.png");

    let xml = r##"<vector xmlns:android="http://schemas.android.com/apk/res/android"
        android:viewportWidth="24"
        android:viewportHeight="24">
        <path
            android:strokeColor="#FF0000FF"
            android:strokeWidth="2"
            android:trimPathEnd="0.5"
            android:pathData="M6,12a6,6 0 1012,0"/>
    </vector>"##;

    fs::write(&xml_path, xml).unwrap();

    let output = Command::new(bin)
        .args([
            xml_path.to_str().unwrap(),
            png_path.to_str().unwrap(),
            "--size",
            "24",
        ])
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let pixmap = Pixmap::load_png(&png_path).unwrap();
    // Counter-clockwise semicircle from (6, 12) to (18, 12) curves downward through (12, 18).
    // First half [0.0, 0.5] spans from (6, 12) down to (12, 18); second half [0.5, 1.0] is trimmed.
    let first_half = pixmap.pixel(7, 15).unwrap();
    assert!(first_half.alpha() > 0 && first_half.blue() > 0);

    let second_half = pixmap.pixel(17, 15).unwrap();
    assert_eq!(second_half.alpha(), 0);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_unresolved_fill_color_falls_back_gracefully() {
    let bin = env!("CARGO_BIN_EXE_xml2png");
    let dir = temp_test_dir("unresolved_fill");
    let xml_path = dir.join("attr_fill.xml");
    let png_path = dir.join("attr_fill.png");

    let xml = r##"<vector xmlns:android="http://schemas.android.com/apk/res/android"
        android:viewportWidth="4"
        android:viewportHeight="4">
        <path
            android:fillColor="?attr/colorControlNormal"
            android:pathData="M0,0h4v4h-4z"/>
    </vector>"##;

    fs::write(&xml_path, xml).unwrap();

    let output = Command::new(bin)
        .args([
            xml_path.to_str().unwrap(),
            png_path.to_str().unwrap(),
            "--size",
            "4",
        ])
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let pixmap = Pixmap::load_png(&png_path).unwrap();
    let px = pixmap.pixel(2, 2).unwrap();
    assert_eq!(px.alpha(), 0);

    let _ = fs::remove_dir_all(&dir);
}
