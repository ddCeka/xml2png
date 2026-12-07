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
use resvg::tiny_skia;

pub fn parse_hex_rgba(color: &str) -> Option<(u8, u8, u8, u8)> {
    let hex = color.trim().strip_prefix('#')?;
    match hex.len() {
        3 => {
            let r = u8::from_str_radix(&hex[0..1], 16).ok()? * 17;
            let g = u8::from_str_radix(&hex[1..2], 16).ok()? * 17;
            let b = u8::from_str_radix(&hex[2..3], 16).ok()? * 17;
            Some((r, g, b, 255))
        }
        4 => {
            let a = u8::from_str_radix(&hex[0..1], 16).ok()? * 17;
            let r = u8::from_str_radix(&hex[1..2], 16).ok()? * 17;
            let g = u8::from_str_radix(&hex[2..3], 16).ok()? * 17;
            let b = u8::from_str_radix(&hex[3..4], 16).ok()? * 17;
            Some((r, g, b, a))
        }
        6 => {
            let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
            let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
            let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
            Some((r, g, b, 255))
        }
        8 => {
            let a = u8::from_str_radix(&hex[0..2], 16).ok()?;
            let r = u8::from_str_radix(&hex[2..4], 16).ok()?;
            let g = u8::from_str_radix(&hex[4..6], 16).ok()?;
            let b = u8::from_str_radix(&hex[6..8], 16).ok()?;
            Some((r, g, b, a))
        }
        _ => None,
    }
}

pub fn resolve_tint(
    raw_tint: &str,
    resolver: &ResourceResolver,
) -> Result<Option<(u8, u8, u8, u8)>, String> {
    let trimmed = raw_tint.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }

    let resolved = resolver.resolve(trimmed);
    if resolved.starts_with("@color/") || resolved.starts_with("@android:color/") {
        return Err(format!("Unresolved tint color resource '{}'", trimmed));
    }

    parse_hex_rgba(resolved)
        .map(Some)
        .ok_or_else(|| format!("Invalid tint color '{}'", trimmed))
}

/// Apply Android's Porter-Duff tint modes and root alpha directly to the premultiplied pixmap.
pub fn apply_tint_and_alpha(
    pixmap: &mut tiny_skia::Pixmap,
    tint: Option<(u8, u8, u8, u8)>,
    tint_mode: &str,
    root_alpha: f32,
) {
    let clamped_alpha = root_alpha.clamp(0.0, 1.0);
    let has_alpha = (clamped_alpha - 1.0).abs() > f32::EPSILON;

    if tint.is_none() && !has_alpha {
        return;
    }

    let mode = if tint_mode.is_empty() {
        "src_in"
    } else {
        tint_mode
    };

    for px in pixmap.pixels_mut() {
        let da = px.alpha() as f32 / 255.0;
        let (mut dr, mut dg, mut db) = if px.alpha() > 0 {
            (
                px.red() as f32 / px.alpha() as f32,
                px.green() as f32 / px.alpha() as f32,
                px.blue() as f32 / px.alpha() as f32,
            )
        } else {
            (0.0, 0.0, 0.0)
        };
        let mut out_a = da;

        if let Some((tr, tg, tb, ta)) = tint {
            let sr = tr as f32 / 255.0;
            let sg = tg as f32 / 255.0;
            let sb = tb as f32 / 255.0;
            let sa = ta as f32 / 255.0;

            match mode {
                "src_in" => {
                    out_a = sa * da;
                    dr = sr;
                    dg = sg;
                    db = sb;
                }
                "src_atop" => {
                    out_a = da;
                    if da > 0.0 {
                        dr = sr * sa + dr * (1.0 - sa);
                        dg = sg * sa + dg * (1.0 - sa);
                        db = sb * sa + db * (1.0 - sa);
                    }
                }
                "multiply" => {
                    // Android PorterDuff.Mode.MULTIPLY: [Sa * Da, Sc * Dc]
                    out_a = sa * da;
                    dr *= sr;
                    dg *= sg;
                    db *= sb;
                }
                "screen" => {
                    out_a = sa + da - sa * da;
                    if out_a > 0.0 {
                        let pr = sr * sa + dr * da - (sr * sa) * (dr * da);
                        let pg = sg * sa + dg * da - (sg * sa) * (dg * da);
                        let pb = sb * sa + db * da - (sb * sa) * (db * da);
                        dr = pr / out_a;
                        dg = pg / out_a;
                        db = pb / out_a;
                    }
                }
                "add" => {
                    out_a = (sa + da).min(1.0);
                    if out_a > 0.0 {
                        let pr = (sr * sa + dr * da).min(1.0);
                        let pg = (sg * sa + dg * da).min(1.0);
                        let pb = (sb * sa + db * da).min(1.0);
                        dr = pr / out_a;
                        dg = pg / out_a;
                        db = pb / out_a;
                    }
                }
                _ => {
                    out_a = sa * da;
                    dr = sr;
                    dg = sg;
                    db = sb;
                }
            }
        }

        out_a *= clamped_alpha;

        let a_u8 = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
        let r_u8 = (dr * out_a * 255.0).round().clamp(0.0, 255.0) as u8;
        let g_u8 = (dg * out_a * 255.0).round().clamp(0.0, 255.0) as u8;
        let b_u8 = (db * out_a * 255.0).round().clamp(0.0, 255.0) as u8;

        if let Some(premul) = tiny_skia::PremultipliedColorU8::from_rgba(r_u8, g_u8, b_u8, a_u8) {
            *px = premul;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_hex_rgba() {
        assert_eq!(parse_hex_rgba("#F00"), Some((255, 0, 0, 255)));
        assert_eq!(parse_hex_rgba("#80F0"), Some((0, 255, 0, 136)));
        assert_eq!(parse_hex_rgba("#112233"), Some((0x11, 0x22, 0x33, 255)));
        assert_eq!(parse_hex_rgba("#80112233"), Some((0x11, 0x22, 0x33, 0x80)));
        assert_eq!(parse_hex_rgba("?attr/colorControlNormal"), None);
    }

    #[test]
    fn test_resolve_tint_validation() {
        let resolver = ResourceResolver::default();
        assert_eq!(resolve_tint("", &resolver), Ok(None));
        assert_eq!(
            resolve_tint("#FF0000", &resolver),
            Ok(Some((255, 0, 0, 255)))
        );
        assert_eq!(
            resolve_tint("@android:color/white", &resolver),
            Ok(Some((255, 255, 255, 255)))
        );
        assert!(resolve_tint("not-a-color", &resolver).is_err());
        assert!(resolve_tint("@color/missing", &resolver).is_err());
        assert!(resolve_tint("@android:color/unknown", &resolver).is_err());
    }

    #[test]
    fn test_tint_and_alpha_compositing() {
        let mut pixmap = tiny_skia::Pixmap::new(1, 1).unwrap();
        pixmap.pixels_mut()[0] =
            tiny_skia::PremultipliedColorU8::from_rgba(255, 255, 255, 255).unwrap();

        apply_tint_and_alpha(&mut pixmap, Some((0, 128, 255, 255)), "src_in", 0.5);

        let px = pixmap.pixels()[0];
        assert_eq!(px.alpha(), 128);
        assert_eq!(px.red(), 0);
        assert_eq!(px.green(), 64);
        assert_eq!(px.blue(), 128);
    }

    #[test]
    fn test_multiply_tint_preserves_transparency() {
        let mut pixmap = tiny_skia::Pixmap::new(2, 1).unwrap();
        pixmap.pixels_mut()[0] =
            tiny_skia::PremultipliedColorU8::from_rgba(255, 255, 255, 255).unwrap();
        pixmap.pixels_mut()[1] = tiny_skia::PremultipliedColorU8::from_rgba(0, 0, 0, 0).unwrap();

        apply_tint_and_alpha(&mut pixmap, Some((128, 64, 255, 255)), "multiply", 1.0);

        let px0 = pixmap.pixels()[0];
        assert_eq!(
            (px0.red(), px0.green(), px0.blue(), px0.alpha()),
            (128, 64, 255, 255)
        );

        let px1 = pixmap.pixels()[1];
        assert_eq!(
            (px1.red(), px1.green(), px1.blue(), px1.alpha()),
            (0, 0, 0, 0)
        );
    }
}
