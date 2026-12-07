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

use clap::Parser;
use std::path::PathBuf;

#[derive(Parser, Debug)]
#[command(about = "Convert Android Vector Drawable XML file(s) to PNG")]
pub struct Args {
    /// Input android vector xml file or directory (flag)
    #[arg(long = "input", conflicts_with = "positional")]
    pub input_flag: Option<PathBuf>,

    /// Output png file or directory (flag)
    #[arg(long = "output", conflicts_with = "positional")]
    pub output_flag: Option<PathBuf>,

    /// Output width and height in pixels
    #[arg(short, long, default_value_t = 512, value_parser = clap::value_parser!(u32).range(1..))]
    pub size: u32,

    /// Recursively search subdirectories when input is a directory
    #[arg(short, long)]
    pub recursive: bool,

    /// Override root tint color (e.g. "#FF0000", "#80FFFFFF", or "@color/accent")
    #[arg(short, long)]
    pub tint: Option<String>,

    /// Additional Android res/ directory to scan for values/colors.xml (can be repeated)
    #[arg(long = "res")]
    pub res_dirs: Vec<PathBuf>,

    /// Prefer values-night/colors.xml over default values/colors.xml when resolving @color/
    #[arg(long)]
    pub night: bool,

    /// Positional arguments: [INPUT] [OUTPUT]
    #[arg(value_name = "ARGS", num_args = 0..=2)]
    pub positional: Vec<PathBuf>,
}
