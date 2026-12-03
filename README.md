# xml2png

A fast, zero-intermediate-file Rust command-line tool for converting Android Vector Drawable XML files into rasterized PNG images.

## Features

- **In-Memory SVG Rendering**: Translates Android Vector Drawable XML directly to SVG in memory and rasterizes it via `resvg` and `tiny-skia` without writing temporary `.svg` files to disk.
- **Custom Output Resolutions**: Render icons at any square pixel dimension via `--size` (defaults to `512x512`).
- **Parallel Batch Directory Conversion**: Convert entire directories (and nested subdirectories with `--recursive`) in parallel across all available CPU cores using `rayon`.
- **Full Color & Alpha Support**: Converts `#AARRGGBB` and `#ARGB` hex colors into RGB plus `fill-opacity` / `stroke-opacity`, combined with `android:fillAlpha` and `android:strokeAlpha`.
- **Path Fill & Stroke Styling**: Supports `android:fillType` (`evenOdd`, `nonZero`), `android:strokeColor`, `android:strokeWidth`, `android:strokeLineCap`, `android:strokeLineJoin`, and `android:strokeMiterLimit`.
- **Recursive Group Transforms & Clip Paths**: Preserves nested `<group>` hierarchies, 2D transformations (`translateX`, `translateY`, `scaleX`, `scaleY`, `rotation`, `pivotX`, `pivotY`), and `<clip-path>` masks.
- **Root Tint & Opacity**: Applies root `<vector>` `android:alpha`, `android:tint`, and `android:tintMode` (`src_in`, `src_atop`, `multiply`, `screen`, `add`) via Porter-Duff pixel compositing, plus a CLI `--tint` override for theme-referenced icons (e.g., `?attr/colorControlNormal`).

## Project Structure

```text
xml2png/
├── Cargo.toml
├── README.md
└── src/
    └── main.rs
```

## Installation & Build

Ensure you have the Rust toolchain installed (`rustc` and `cargo`), then build the release binary:

```bash
cargo build --release
```

The compiled executable will be located at `target/release/xml2png` (or `target/release/xml2png.exe` on Windows).

## Usage

### Syntax

```bash
xml2png [OPTIONS] [INPUT] [OUTPUT]
```

### Options

| Flag | Short | Description | Default |
| :--- | :--- | :--- | :--- |
| `--input <PATH>` | | Input Android Vector Drawable `.xml` file or directory | Positional arg 1 |
| `--output <PATH>` | | Output `.png` file or target directory | `<input>.png` or in-place |
| `--size <PIXELS>` | `-s` | Output width and height in pixels (must be `>= 1`) | `512` |
| `--recursive` | `-r` | Recursively search subdirectories when input is a directory | `false` |
| `--tint <HEX>` | `-t` | Override root tint color (e.g., `"#FFFFFF"` or `"#80FF0000"`) | XML `android:tint` |
| `--help` | `-h` | Print help information | |

### Examples

**1. Convert a single file (creates `ic_launcher.png` at 512x512):**
```bash
xml2png ic_launcher.xml
```

**2. Convert a single file with custom output path and 1024x1024 resolution:**
```bash
xml2png --input ic_launcher.xml --output ./out/icon_1024.png --size 1024
```

**3. Apply a custom tint color (useful for Material icons with `?attr/...` tints):**
```bash
xml2png ic_settings.xml --tint "#1A73E8" --size 256
```

**4. Batch-convert all `.xml` files in a directory in-place:**
```bash
xml2png ./res/drawable
```

**5. Recursively batch-convert a resource folder into a separate output directory:**
```bash
xml2png ./res ./png_export --recursive --size 512
```

## Exit Codes

| Code | Meaning |
| :--- | :--- |
| `0` | Conversion completed successfully |
| `11` | Missing input file or directory argument |
| `22` | Input path does not exist, cannot be read, or conversion failed |
