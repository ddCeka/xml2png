# xml2png

A fast, pure-Rust CLI tool to convert Android Vector Drawable XML files (`.xml`) into high-resolution PNG images (`.png`).

## Features

- **In-Memory SVG Rasterization:** Converts Android `<vector>` drawables directly to PNG in memory via `resvg` and `tiny-skia` with zero temporary SVG files on disk.
- **Automatic `@color/...` Resource Resolution:** Automatically discovers the parent `res/values/` folder to resolve `@color/` tokens (including chained color aliases), with `--res` support for multi-module Android projects (such as Mihon) and `--night` support for `res/values-night/` dark-mode palettes.
- **Custom Output Resolutions:** Configurable square output dimensions via `-s` / `--size` (defaults to `512x512`).
- **Linear & Radial Gradients:** Supports `<aapt:attr name="android:fillColor">` and `<aapt:attr name="android:strokeColor">` `<gradient>` definitions, multi-stop `<item>` tags, shorthand `startColor`/`centerColor`/`endColor` attributes, and `tileMode` (`clamp`, `repeat`, `mirror`).
- **Full Color & Alpha Support:** Translates Android `#AARRGGBB` and `#ARGB` hex values into SVG `fill-opacity` / `stroke-opacity`, multiplied with `android:fillAlpha` and `android:strokeAlpha`.
- **Winding Rules & Strokes:** Maps `android:fillType` (`evenOdd` / `nonZero`) and complete stroke styling (`strokeColor`, `strokeWidth`, `strokeAlpha`, `strokeLineCap`, `strokeLineJoin`, `strokeMiterLimit`).
- **Nested `<group>` Transforms & `<clip-path>`:** Recursively preserves group hierarchies, pivot-based transformations (`translateX/Y`, `scaleX/Y`, `rotation`, `pivotX/Y`), and `<clip-path>` masks.
- **Root `<vector>` Tinting & Opacity:** Applies Android Porter-Duff `android:tintMode` (`src_in`, `src_atop`, `multiply`, `screen`, `add`) and `android:alpha`, plus an optional CLI `--tint` override.
- **Parallel Batch Conversion:** Converts entire directories (and nested subdirectories with `--recursive`) in parallel across all CPU cores using `rayon`.

## Project Layout

```text
xml2png/
├── .github/
│   └── workflows/
│       └── ci.yml        # GitHub Actions CI & release workflow
├── Cargo.toml
├── README.md
├── src/
│   └── main.rs           # CLI implementation & unit tests
└── tests/
    └── cli_tests.rs      # End-to-end CLI integration tests
```

## Installation & Building

Ensure you have [Rust and Cargo](https://rustup.rs/) installed, then build the release binary:

```bash
cargo build --release
```

The compiled executable will be located at `target/release/xml2png` (or `target/release/xml2png.exe` on Windows).

## CLI Options

```text
Usage: xml2png [OPTIONS] [ARGS]...

Arguments:
  [ARGS]...  Positional arguments: [INPUT] [OUTPUT]

Options:
      --input <INPUT_FLAG>    Input android vector xml file or directory (flag)
      --output <OUTPUT_FLAG>  Output png file or directory (flag)
  -s, --size <SIZE>           Output width and height in pixels [default: 512]
  -r, --recursive             Recursively search subdirectories when input is a directory
  -t, --tint <TINT>           Override root tint color (e.g. "#FF0000", "#80FFFFFF", or "@color/primary")
      --res <RES_DIRS>        Additional Android `res/` directory to load `values/colors.xml` from (can be repeated)
      --night                 Include `values-night/colors.xml` overrides when resolving `@color/...` references
  -h, --help                  Print help
```

## Usage Examples

### Single File Conversion

Convert `ic_launcher.xml` to `ic_launcher.png` at the default `512x512` resolution:

```bash
xml2png ic_launcher.xml
```

Specify a custom output path and `1024x1024` resolution:

```bash
xml2png --input ic_launcher.xml --output ./build/icon_1024.png --size 1024
```

### Android Resource Resolution (`@color/...` & Multi-Module Projects)

When converting a file inside a standard Android resource tree, `xml2png` automatically walks up to find `res/values/*.xml`:

```bash
xml2png app/src/main/res/drawable-anydpi-v26/ic_launcher.xml --size 1024
```

Resolve dark-mode colors from `res/values-night/*.xml`:

```bash
xml2png app/src/main/res/drawable/ic_splash.xml --night
```

For multi-module projects like **Mihon** where shared color tokens live in separate Gradle modules, pass one or more `--res` directories:

```bash
xml2png app/src/main/res/drawable-anydpi-v26/ic_launcher.xml \
  --res app/src/main/res \
  --res core/common/src/main/res \
  --res presentation-core/src/main/res \
  --size 1024
```

### Applying a Custom Tint Override

Override `android:tint` (useful for Material icons referencing theme attributes like `?attr/colorControlNormal` or named colors):

```bash
xml2png ic_settings.xml --tint "#FFFFFF" --size 256
```

### Batch Directory Conversion

Convert all `.xml` vector drawables inside a folder in-place:

```bash
xml2png ./res/drawable
```

Recursively convert an entire `res/` directory into a separate output folder at `1024x1024`:

```bash
xml2png ./res ./png_out --recursive --size 1024
```

## Running Tests

Run the unit and CLI integration test suite with:

```bash
cargo test
```

## Exit Codes

| Code | Meaning |
| :--- | :--- |
| `0` | Success |
| `11` | Missing input file or directory argument |
| `22` | Input path does not exist or failed to read/parse/write |
