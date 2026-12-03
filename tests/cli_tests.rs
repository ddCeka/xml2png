use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

fn temp_test_dir(prefix: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("xml2png_{}_{}_{}", prefix, std::process::id(), nanos));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn sample_vector_xml(color: &str) -> String {
    format!(
        r#"<vector xmlns:android="http://schemas.android.com/apk/res/android"
            android:width="24dp"
            android:height="24dp"
            android:viewportWidth="24"
            android:viewportHeight="24">
            <path
                android:fillColor="{}"
                android:pathData="M2,2h20v20h-20z"/>
        </vector>"#,
        color
    )
}

#[test]
fn test_single_file_conversion_with_custom_size() {
    let dir = temp_test_dir("single");
    let input_xml = dir.join("ic_box.xml");
    let output_png = dir.join("ic_box_custom.png");

    fs::write(&input_xml, sample_vector_xml("#FF3B82F6")).unwrap();

    let status = Command::new(env!("CARGO_BIN_EXE_xml2png"))
        .args([
            "--input",
            input_xml.to_str().unwrap(),
            "--output",
            output_png.to_str().unwrap(),
            "--size",
            "64",
        ])
        .status()
        .expect("Failed to execute xml2png binary");

    assert!(status.success());
    assert!(output_png.exists());

    // Verify PNG magic bytes and IHDR width/height (64x64)
    let png_bytes = fs::read(&output_png).unwrap();
    assert_eq!(&png_bytes[0..8], b"\x89PNG\r\n\x1a\n");
    let width = u32::from_be_bytes(png_bytes[16..20].try_into().unwrap());
    let height = u32::from_be_bytes(png_bytes[20..24].try_into().unwrap());
    assert_eq!(width, 64);
    assert_eq!(height, 64);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_recursive_batch_directory_conversion() {
    let dir = temp_test_dir("batch");
    let in_dir = dir.join("drawable");
    let nested_dir = in_dir.join("nested");
    let out_dir = dir.join("out_pngs");

    fs::create_dir_all(&nested_dir).unwrap();
    fs::write(in_dir.join("icon_one.xml"), sample_vector_xml("#FF0000")).unwrap();
    fs::write(nested_dir.join("icon_two.xml"), sample_vector_xml("#00FF00")).unwrap();

    let status = Command::new(env!("CARGO_BIN_EXE_xml2png"))
        .args([
            in_dir.to_str().unwrap(),
            out_dir.to_str().unwrap(),
            "--recursive",
            "--size",
            "32",
        ])
        .status()
        .expect("Failed to execute xml2png binary");

    assert!(status.success());
    assert!(out_dir.join("icon_one.png").exists());
    assert!(out_dir.join("nested").join("icon_two.png").exists());

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_missing_input_exits_with_code_11() {
    let status = Command::new(env!("CARGO_BIN_EXE_xml2png"))
        .status()
        .expect("Failed to execute xml2png binary");

    assert_eq!(status.code(), Some(11));
}

#[test]
fn test_nonexistent_file_exits_with_code_22() {
    let status = Command::new(env!("CARGO_BIN_EXE_xml2png"))
        .arg("does_not_exist_12345.xml")
        .status()
        .expect("Failed to execute xml2png binary");

    assert_eq!(status.code(), Some(22));
}
