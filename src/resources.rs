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

use quick_xml::events::Event;
use quick_xml::{Reader, XmlVersion};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Default, Clone)]
pub struct ResourceResolver {
    colors: HashMap<String, String>,
}

impl ResourceResolver {
    pub fn from_paths(input_path: &Path, extra_res_dirs: &[PathBuf], night: bool) -> Self {
        let mut resolver = Self::default();
        let mut seen_res_dirs = HashSet::new();

        if let Some(detected) = Self::find_res_dir(input_path) {
            resolver.load_res_dir(&detected, night);
            seen_res_dirs.insert(detected);
        }

        for dir in extra_res_dirs {
            if dir.is_dir() && !seen_res_dirs.contains(dir) {
                resolver.load_res_dir(dir, night);
                seen_res_dirs.insert(dir.clone());
            }
        }

        resolver
    }

    fn find_res_dir(start: &Path) -> Option<PathBuf> {
        let mut current = if start.is_file() {
            start.parent()?.to_path_buf()
        } else {
            start.to_path_buf()
        };

        for _ in 0..5 {
            if current.file_name().and_then(|n| n.to_str()) == Some("res") {
                return Some(current);
            }
            let candidate_res = current.join("res");
            if candidate_res.is_dir() {
                return Some(candidate_res);
            }
            if !current.pop() {
                break;
            }
        }
        None
    }

    fn load_res_dir(&mut self, res_dir: &Path, night: bool) {
        let values_dir = res_dir.join("values");
        if values_dir.is_dir() {
            self.load_values_folder(&values_dir);
        }

        if night {
            let night_dir = res_dir.join("values-night");
            if night_dir.is_dir() {
                self.load_values_folder(&night_dir);
            }
        }
    }

    fn load_values_folder(&mut self, folder: &Path) {
        let Ok(entries) = fs::read_dir(folder) else {
            return;
        };

        let mut files: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.is_file()
                    && p.extension()
                        .map(|ext| ext.eq_ignore_ascii_case("xml"))
                        .unwrap_or(false)
            })
            .collect();
        files.sort();

        for file in files {
            if let Ok(xml) = fs::read_to_string(&file) {
                self.parse_colors_xml(&xml);
            }
        }
    }

    fn parse_colors_xml(&mut self, xml: &str) {
        let mut reader = Reader::from_str(xml);
        reader.config_mut().trim_text(true);

        let mut current_color_name: Option<String> = None;

        loop {
            match reader.read_event() {
                Ok(Event::Start(ref e)) if e.name().as_ref() == "color" => {
                    current_color_name = None;
                    for attr in e.attributes().flatten() {
                        if attr.key.as_ref() == "name" {
                            if let Ok(val) = attr.normalized_value(XmlVersion::Implicit1_0) {
                                current_color_name = Some(val.into_owned());
                            }
                        }
                    }
                }
                Ok(Event::Text(e)) => {
                    if let Some(ref name) = current_color_name {
                        self.colors.insert(name.clone(), e.trim().to_string());
                    }
                }
                Ok(Event::End(ref e)) if e.name().as_ref() == "color" => {
                    current_color_name = None;
                }
                Ok(Event::Eof) | Err(_) => break,
                _ => {}
            }
        }
    }

    fn resolve_android_builtin(name: &str) -> Option<&'static str> {
        match name {
            "white" => Some("#FFFFFFFF"),
            "black" => Some("#FF000000"),
            "transparent" => Some("#00000000"),
            "darker_gray" => Some("#FFAAAAAA"),
            "background_dark" => Some("#FF000000"),
            "background_light" => Some("#FFFFFFFF"),
            "primary_text_dark" => Some("#FFFFFFFF"),
            "primary_text_light" => Some("#FF000000"),
            "secondary_text_dark" => Some("#FFBEBEBE"),
            "secondary_text_light" => Some("#FF323232"),
            "tab_indicator_text" => Some("#FF808080"),
            "widget_edittext_dark" => Some("#FF000000"),
            "holo_blue_light" => Some("#FF33B5E5"),
            "holo_blue_dark" => Some("#FF0099CC"),
            "holo_blue_bright" => Some("#FF00DDFF"),
            "holo_green_light" => Some("#FF99CC00"),
            "holo_green_dark" => Some("#FF669900"),
            "holo_red_light" => Some("#FFFF4444"),
            "holo_red_dark" => Some("#FFCC0000"),
            "holo_orange_light" => Some("#FFFFBB33"),
            "holo_orange_dark" => Some("#FFFF8800"),
            "holo_purple" => Some("#FFAA66CC"),
            _ => None,
        }
    }

    pub fn resolve<'a>(&'a self, value: &'a str) -> &'a str {
        let mut current = value.trim();

        if let Some(builtin) = current.strip_prefix("@android:color/") {
            return Self::resolve_android_builtin(builtin).unwrap_or(current);
        }

        if !current.starts_with("@color/") {
            return current;
        }

        let mut visited = [""; 16];
        let mut depth = 0;

        while let Some(name) = current.strip_prefix("@color/") {
            if depth >= visited.len() || visited[..depth].contains(&name) {
                break;
            }
            visited[depth] = name;
            depth += 1;

            match self.colors.get(name) {
                Some(resolved) => current = resolved.trim(),
                None => break,
            }
        }

        if let Some(builtin) = current.strip_prefix("@android:color/") {
            return Self::resolve_android_builtin(builtin).unwrap_or(current);
        }

        current
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::svg::{drawable_to_svg, AndroidVectorDrawable};
    use quick_xml::de::from_str;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn test_android_builtin_colors() {
        let resolver = ResourceResolver::default();
        assert_eq!(resolver.resolve("@android:color/white"), "#FFFFFFFF");
        assert_eq!(resolver.resolve("@android:color/black"), "#FF000000");
        assert_eq!(resolver.resolve("@android:color/transparent"), "#00000000");
        assert_eq!(
            resolver.resolve("@android:color/holo_blue_light"),
            "#FF33B5E5"
        );
        assert_eq!(
            resolver.resolve("@android:color/unknown_color"),
            "@android:color/unknown_color"
        );
    }

    #[test]
    fn test_resource_resolution_day_night_and_aliases() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let base_dir = std::env::temp_dir().join(format!("xml2png_res_test_{}", nanos));
        let values_dir = base_dir.join("res/values");
        let night_dir = base_dir.join("res/values-night");
        let drawable_dir = base_dir.join("res/drawable");

        fs::create_dir_all(&values_dir).unwrap();
        fs::create_dir_all(&night_dir).unwrap();
        fs::create_dir_all(&drawable_dir).unwrap();

        fs::write(
            values_dir.join("colors.xml"),
            r##"
            <resources>
                <color name="md_theme_primary">#6750A4</color>
                <color name="ic_launcher_background">@color/md_theme_primary</color>
                <color name="system_white">@android:color/white</color>
            </resources>
            "##,
        )
        .unwrap();

        fs::write(
            night_dir.join("colors.xml"),
            r##"
            <resources>
                <color name="md_theme_primary">#D0BCFF</color>
            </resources>
            "##,
        )
        .unwrap();

        let xml = r##"
        <vector xmlns:android="http://schemas.android.com/apk/res/android"
            android:viewportWidth="24"
            android:viewportHeight="24">
            <path
                android:pathData="M0,0h24v24h-24z"
                android:fillColor="@color/ic_launcher_background" />
        </vector>
        "##;
        let xml_file = drawable_dir.join("ic_test.xml");
        fs::write(&xml_file, xml).unwrap();

        let day_resolver = ResourceResolver::from_paths(&xml_file, &[], false);
        assert_eq!(
            day_resolver.resolve("@color/ic_launcher_background"),
            "#6750A4"
        );
        assert_eq!(day_resolver.resolve("@color/system_white"), "#FFFFFFFF");
        let drawable: AndroidVectorDrawable = from_str(xml).unwrap();
        let day_svg = drawable_to_svg(&drawable, &day_resolver);
        assert!(day_svg.contains(r##"fill="#6750A4""##));

        let night_resolver = ResourceResolver::from_paths(&xml_file, &[], true);
        assert_eq!(
            night_resolver.resolve("@color/ic_launcher_background"),
            "#D0BCFF"
        );

        let _ = fs::remove_dir_all(&base_dir);
    }
}
