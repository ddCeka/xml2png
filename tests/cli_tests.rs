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

use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

fn unique_temp_dir(prefix: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("{}_{}_{}", prefix, std::process::id(), nanos));
    fs::create_dir_all(&dir).unwrap();
    dir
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
fn test_single_file_conversion_with_custom_size() {
    let bin = env!("CARGO_BIN_EXE_xml2png");
    let temp_dir = unique_temp_dir("xml2png_single");
    let xml_path = temp_dir.join("ic_test.xml");
    let png_path = temp_dir.join("ic_test.png");

    let sample_xml = r##"<vector xmlns:android="http://schemas.android.com/apk/res/android"
        android:width="24dp"
        android:height="24dp"
        android:viewportWidth="24"
        android:viewportHeight="24">
        <path
            android:fillColor="#FF2196F3"
            android:pathData="M2,2 L22,2 L22,22 L2,22 Z" />
    </vector>"##;

    fs::write(&xml_path, sample_xml).unwrap();

    let status = Command::new(bin)
        .args([
            "--input",
            xml_path.to_str().unwrap(),
            "--output",
            png_path.to_str().unwrap(),
            "--size",
            "64",
        ])
        .status()
        .unwrap();

    assert!(status.success());
    assert!(png_path.exists());

    let png_bytes = fs::read(&png_path).unwrap();
    assert_eq!(&png_bytes[0..8], b"PNG

");

    let width = u32::from_be_bytes(png_bytes[16..20].try_into().unwrap());
    let height = u32::from_be_bytes(png_bytes[20..24].try_into().unwrap());
    assert_eq!(width, 64);
    assert_eq!(height, 64);

    let _ = fs::remove_dir_all(&temp_dir);
}

#[test]
fn test_recursive_batch_directory_conversion() {
    let bin = env!("CARGO_BIN_EXE_xml2png");
    let temp_dir = unique_temp_dir("xml2png_batch");
    let in_dir = temp_dir.join("res");
    let nested_dir = in_dir.join("drawable-anydpi");
    let out_dir = temp_dir.join("out");

    fs::create_dir_all(&nested_dir).unwrap();

    let sample_xml = r##"<vector xmlns:android="http://schemas.android.com/apk/res/android"
        android:width="24dp"
        android:height="24dp"
        android:viewportWidth="24"
        android:viewportHeight="24">
        <path
            android:fillColor="#4CAF50"
            android:pathData="M4,4 L20,4 L12,20 Z" />
    </vector>"##;

    fs::write(in_dir.join("icon_root.xml"), sample_xml).unwrap();
    fs::write(nested_dir.join("icon_nested.xml"), sample_xml).unwrap();

    let status = Command::new(bin)
        .args([
            in_dir.to_str().unwrap(),
            out_dir.to_str().unwrap(),
            "--recursive",
            "--size",
            "32",
        ])
        .status()
        .unwrap();

    assert!(status.success());
    assert!(out_dir.join("icon_root.png").exists());
    assert!(out_dir.join("drawable-anydpi").join("icon_nested.png").exists());

    let _ = fs::remove_dir_all(&temp_dir);
}
