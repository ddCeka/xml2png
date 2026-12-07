# xml2png

[![License: GPL v3](https://img.shields.io/badge/License-GPLv3-blue.svg)](LICENSE)

A fast, zero-dependency-at-runtime command-line tool written in Rust that converts Android Vector Drawable `.xml` files (or entire directories of drawables) directly into `.png` images in memory.

## Features

- **In-Memory SVG Rasterization**: Parses Android Vector XML and renders directly via `usvg` and `resvg` without writing intermediate `.svg` files to disk.
- **Aspect-Ratio Preserving Output**: Configure output bounding dimensions with `--size` / `-s` (defaults to `512x512`). Non-square drawables (`viewportWidth != viewportHeight`) are uniformly scaled and centered on a transparent square canvas without distortion.
- **Full Color & Alpha Support**: Converts `#AARRGGBB` and `#ARGB` hex colors into SVG `fill-opacity` / `stroke-opacity` and combines them with `android:fillAlpha` and `android:strokeAlpha`.
- **Linear & Radial Gradients**: Supports `<aapt:attr name="android:fillColor">` and `<aapt:attr name="android:strokeColor">` with `<gradient>` definitions (`linear` and `radial`), multi-stop `<item>` tags, `startColor`/`centerColor`/`endColor` shorthand, and `tileMode` (`clamp`, `repeat`, `mirror`).
- **Automatic Android Resource Resolution**: Auto-discovers parent `res/values/` folders from your input path, resolves chained `@color/...` aliases and built-in `@android:color/*` framework constants (e.g., `white`, `black`, `transparent`, Holo palette), supports multi-module `--res <DIR>` roots, and overlays `values-night` palettes via `--night`.
- **Strokes, Trim Paths & Winding Rules**: Supports `strokeColor`, `strokeWidth`, `strokeAlpha`, `strokeLineCap`, `strokeLineJoin`, `strokeMiterLimit`, `trimPathStart`, `trimPathEnd`, `trimPathOffset`, and `fillType` (`evenOdd` / `nonZero`).
- **Nested Groups & Clip Paths**: Recursively applies Android `<group>` transforms (`translateX`, `translateY`, `scaleX`, `scaleY`, `rotation`, `pivotX`, `pivotY`) and `<clip-path>` masks in local coordinate space.
- **Root `<vector>` Tint & Opacity**: Applies `android:tint`, `android:tintMode` (`src_in`, `src_atop`, `multiply`, `screen`, `add`), and `android:alpha`, plus an optional `--tint` CLI override.
- **Parallel Batch Conversion**: Converts entire directories (and nested subdirectories with `--recursive`) across all CPU cores using `rayon`.

## Project Layout

```text
xml2png/
├── .github/
│   └── workflows/
│       └── ci.yml        # GitHub Actions CI & cross-platform release workflow
├── Cargo.toml
├── LICENSE               # GNU General Public License v3.0
├── README.md
├── src/
│   ├── main.rs           # Entry point, batch directory traversal & rendering pipeline
│   ├── cli.rs            # Command-line argument definitions
│   ├── resources.rs      # Android res/ discovery, colors.xml & @android:color/* resolution
│   ├── svg.rs            # Vector Drawable XML deserialization & SVG serialization
│   └── tint.rs           # Hex RGBA parsing & premultiplied Porter-Duff compositing
└── tests/
    └── cli_tests.rs      # End-to-end integration tests
```

## Installation & Build

Ensure you have the [Rust toolchain](https://rustup.rs) installed, then build an optimized release binary:

```bash
cargo build --release
```

The compiled executable will be located at `target/release/xml2png` (or `target\release\xml2png.exe` on Windows).

## Usage

```bash
xml2png [OPTIONS] [INPUT] [OUTPUT]
```

### Options

| Flag / Argument | Description | Default |
| :--- | :--- | :--- |
| `[INPUT]` / `--input <PATH>` | Input Android Vector Drawable `.xml` file or directory | *(Required)* |
| `[OUTPUT]` / `--output <PATH>` | Output `.png` file or destination directory | `<INPUT>.png` or in-place directory |
| `-s, --size <PIXELS>` | Output canvas width and height in pixels (must be `>= 1`, preserves aspect ratio) | `512` |
| `-r, --recursive` | Recursively search subdirectories when `INPUT` is a directory | `false` |
| `-t, --tint <COLOR>` | Override root tint color (`#RGB`, `#ARGB`, `#RRGGBB`, `#AARRGGBB`, `@color/...`, or `@android:color/...`) | Uses XML `android:tint` |
| `--res <DIR>` | Additional Android `res/` directory for `@color/...` lookup (repeatable) | Auto-detected from `INPUT` |
| `--night` | Prefer `values-night` color resources over default `values` | `false` |
| `-h, --help` | Print CLI help information | — |

### Examples

**Convert a single XML file (outputs `ic_launcher.png` at 512×512):**
```bash
xml2png ic_launcher.xml
```

**Convert at 1024×1024 using explicit flags:**
```bash
xml2png --input ic_launcher.xml --output icon_1024.png --size 1024
```

**Apply a custom tint color (supports hex, `@color/...`, and `@android:color/...`):**
```bash
xml2png ic_settings.xml --tint "@android:color/white" --size 256
```

**Convert a drawable inside an Android project (auto-detects `../values/colors.xml`):**
```bash
xml2png app/src/main/res/drawable/ic_launcher.xml
```

**Convert a multi-module project drawable (e.g. Mihon) with shared resource roots and dark palette:**
```bash
xml2png app/src/main/res/drawable/ic_launcher.xml \
  --res app/src/main/res \
  --res core/common/src/main/res \
  --night
```

**Batch-convert a directory of drawables into an output folder:**
```bash
xml2png ./res/drawable ./png_out --size 512
```

**Recursively convert an entire resource directory while preserving folder structure:**
```bash
xml2png ./res ./png_out --recursive
```

## Exit Codes

| Code | Meaning |
| :--- | :--- |
| `0` | Success |
| `11` | Missing input file or directory argument |
| `22` | Input path does not exist, unreadable file/directory, invalid/unresolved `--tint`, or conversion failure |

## Running Tests

Run the unit and integration test suite with Cargo:

```bash
cargo test
```

## License

This project is licensed under the [**GNU General Public License v3.0 (GPL-3.0-only)**](LICENSE).
