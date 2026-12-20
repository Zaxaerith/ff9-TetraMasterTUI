// SPDX-License-Identifier: GPL-3.0-only
//! Generic `.px v3` multi-resolution transparent pixel sprite parser supporting arbitrary
//! even-height `---WxH---` grids and `source:` provenance metadata (`--original-art-only`).

use crate::{data::Result, theme::Rgb};
use std::collections::BTreeMap;

#[derive(Debug, Clone)]
pub struct Grid {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<Option<Rgb>>,
}

#[derive(Debug, Clone)]
pub struct Sprite {
    pub source: String,
    grids: Vec<Grid>,
}

fn parse_grid_header(header: &str) -> Option<(usize, usize)> {
    let inner = header.strip_prefix("---")?.strip_suffix("---")?;
    let (w_str, h_str) = inner.split_once('x')?;
    let w: usize = w_str.parse().ok()?;
    let h: usize = h_str.parse().ok()?;
    if w == 0 || h == 0 || !h.is_multiple_of(2) {
        return None;
    }
    Some((w, h))
}

impl Sprite {
    pub fn parse(text: &str) -> Result<Self> {
        let mut palette = BTreeMap::new();
        let mut grids = Vec::new();
        let mut source = String::new();
        let mut lines = text.lines().map(str::trim);
        let mut format = false;

        while let Some(line) = lines.next() {
            if line == "format: px3" {
                format = true;
            } else if let Some(val) = line.strip_prefix("source:") {
                source = val.trim().to_owned();
            } else if line == "---palette---" {
                while let Some(row) = lines.next() {
                    if row.starts_with("---") {
                        let mut header = row;
                        loop {
                            let (width, height) = parse_grid_header(header)
                                .ok_or_else(|| format!("invalid px3 grid {header}"))?;
                            if grids
                                .iter()
                                .any(|grid: &Grid| grid.width == width && grid.height == height)
                            {
                                return Err("duplicate px3 grid".into());
                            }
                            let mut pixels = Vec::with_capacity(width * height);
                            for _ in 0..height {
                                let row = lines.next().ok_or("truncated px3 grid")?;
                                if row.chars().count() != width {
                                    return Err("invalid px3 row width".into());
                                }
                                for pixel in row.chars() {
                                    pixels.push(if pixel == '.' {
                                        None
                                    } else {
                                        Some(*palette.get(&pixel).ok_or("unknown palette key")?)
                                    });
                                }
                            }
                            grids.push(Grid {
                                width,
                                height,
                                pixels,
                            });
                            match lines.find(|line| !line.is_empty() && !line.starts_with('#')) {
                                Some(next) => header = next,
                                None => break,
                            }
                        }
                        break;
                    }
                    if row.is_empty() || row.starts_with('#') {
                        continue;
                    }
                    let (key, color) = row.split_once("=#").ok_or("invalid px3 palette entry")?;
                    let key = key
                        .chars()
                        .next()
                        .filter(|_| key.chars().count() == 1)
                        .ok_or("invalid px3 key")?;
                    if key == '.'
                        || color.len() != 6
                        || !color.bytes().all(|byte| byte.is_ascii_hexdigit())
                    {
                        return Err("invalid px3 color".into());
                    }
                    let rgb = Rgb(
                        u8::from_str_radix(&color[0..2], 16)?,
                        u8::from_str_radix(&color[2..4], 16)?,
                        u8::from_str_radix(&color[4..6], 16)?,
                    );
                    if palette.insert(key, rgb).is_some() {
                        return Err("duplicate palette key".into());
                    }
                }
            }
        }

        if !format || grids.is_empty() || palette.is_empty() {
            return Err("missing px3 format, palette or grid".into());
        }
        Ok(Self { source, grids })
    }

    pub fn is_original(&self) -> bool {
        self.source == "original-tmt"
    }

    /// Select the grid closest to target terminal cell dimensions `(width, height * 2)` pixels.
    pub fn grid(&self, width: u16, height: u16) -> &Grid {
        let target_w = usize::from(width);
        let target_h = usize::from(height) * 2;
        self.grids
            .iter()
            .min_by_key(|grid| grid.width.abs_diff(target_w) + grid.height.abs_diff(target_h))
            .expect("parsed px3 grid")
    }

    /// Return the highest-resolution grid stored in this sprite.
    #[allow(dead_code)]
    pub fn highest_grid(&self) -> &Grid {
        self.grids
            .iter()
            .max_by_key(|grid| grid.width * grid.height)
            .expect("parsed px3 grid")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_generic_even_height_grid_and_source() {
        let sample = "\
# SPDX-License-Identifier: GPL-3.0-only
format: px3
source: original-tmt
---palette---
A=#FF00AA
---4x2---
.AA.
A..A
";
        let sprite = Sprite::parse(sample).expect("parse sample");
        assert!(sprite.is_original());
        let g = sprite.highest_grid();
        assert_eq!((g.width, g.height), (4, 2));
        assert_eq!(g.pixels[0], None);
        assert_eq!(g.pixels[1], Some(Rgb(0xFF, 0x00, 0xAA)));
    }
}
