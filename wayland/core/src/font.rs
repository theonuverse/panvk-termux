//! The embedded font for window titles: an alpha atlas of DejaVu Sans (`data/font.bin`, made by `scripts/gen-font.py`).
//! Text is laid out in atlas pixels; `windows.rs` scales it to the title bar and the renderer draws one quad per glyph.

use std::collections::HashMap;
use std::sync::OnceLock;

pub struct Glyph {
    /// position and size in the atlas (pixels)
    pub x: u16,
    pub y: u16,
    pub w: u8,
    pub h: u8,
    /// offset from the pen position / baseline (y up) to the glyph's top-left corner
    pub bx: i8,
    pub by: i8,
    pub advance: u8,
}

pub struct Font {
    pub atlas_w: u32,
    pub atlas_h: u32,
    pub line_height: u32,
    pub ascent: u32,
    glyphs: HashMap<u32, Glyph>,
    coverage: &'static [u8],
}

/// One glyph placed by `Font::layout`: destination rectangle (atlas pixel units, origin = pen start, y down from the line top).
pub struct Placed {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    /// atlas rectangle as the renderer wants it: u0, v0, du, dv (normalised)
    pub uv: [f32; 4],
}

const DATA: &[u8] = include_bytes!("../data/font.bin");

pub fn font() -> &'static Font {
    static F: OnceLock<Font> = OnceLock::new();
    F.get_or_init(|| Font::parse(DATA).expect("embedded font"))
}

impl Font {
    fn parse(d: &'static [u8]) -> Option<Font> {
        if d.get(..4)? != b"TWLF" {
            return None;
        }
        let u16at = |o: usize| u16::from_le_bytes([d[o], d[o + 1]]);
        let n = u16at(4) as usize;
        let (aw, ah) = (u16at(6) as u32, u16at(8) as u32);
        let (line_height, ascent) = (d[10] as u32, d[11] as u32);
        let mut glyphs = HashMap::new();
        let mut o = 12;
        for _ in 0..n {
            let c = u32::from_le_bytes([d[o], d[o + 1], d[o + 2], d[o + 3]]);
            glyphs.insert(c, Glyph { x: u16at(o + 4), y: u16at(o + 6), w: d[o + 8], h: d[o + 9], bx: d[o + 10] as i8, by: d[o + 11] as i8, advance: d[o + 12] });
            o += 13;
        }
        let coverage = d.get(o..o + (aw * ah) as usize)?;
        Some(Font { atlas_w: aw, atlas_h: ah, line_height, ascent, glyphs, coverage })
    }

    /// The atlas as premultiplied BGRA (white text: every channel is the coverage), for the GPU.
    pub fn bgra(&self) -> Vec<u8> {
        self.coverage.iter().flat_map(|&a| [a, a, a, a]).collect()
    }

    fn glyph(&self, c: char) -> &Glyph {
        self.glyphs.get(&(c as u32)).or_else(|| self.glyphs.get(&('?' as u32))).expect("? is in the font")
    }

    /// Width of `text` in atlas pixels.
    pub fn width(&self, text: &str) -> u32 {
        text.chars().map(|c| self.glyph(c).advance as u32).sum()
    }

    /// Glyph quads for `text`, cut with an ellipsis so that it fits `max_w` atlas pixels. Control characters become spaces.
    pub fn layout(&self, text: &str, max_w: u32) -> Vec<Placed> {
        let clean: String = text.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
        let mut chars: Vec<char> = clean.chars().collect();
        if self.width(&clean) > max_w {
            let dots = self.glyph('\u{2026}').advance as u32;
            while !chars.is_empty() && chars.iter().map(|&c| self.glyph(c).advance as u32).sum::<u32>() + dots > max_w {
                chars.pop();
            }
            chars.push('\u{2026}');
            if chars.iter().map(|&c| self.glyph(c).advance as u32).sum::<u32>() > max_w {
                return vec![];
            }
        }
        let mut pen = 0.0f32;
        let mut out = Vec::new();
        for c in chars {
            let g = self.glyph(c);
            if g.w > 0 && g.h > 0 {
                out.push(Placed {
                    x: pen + g.bx as f32,
                    y: self.ascent as f32 - g.by as f32,
                    w: g.w as f32,
                    h: g.h as f32,
                    uv: [g.x as f32 / self.atlas_w as f32, g.y as f32 / self.atlas_h as f32, g.w as f32 / self.atlas_w as f32, g.h as f32 / self.atlas_h as f32],
                });
            }
            pen += g.advance as f32;
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_font_loads_and_lays_out_text() {
        let f = font();
        assert!(f.line_height > 10 && f.ascent < f.line_height);
        let q = f.layout("Hello", 10_000);
        assert_eq!(q.len(), 5);
        assert!(q.windows(2).all(|w| w[1].x > w[0].x), "glyphs advance left to right");
        // unknown characters fall back to '?'
        assert_eq!(f.layout("日", 10_000).len(), 1);
        // a narrow bar cuts with an ellipsis and never exceeds the width
        let wide = f.width("A very long window title that does not fit");
        let cut = f.layout("A very long window title that does not fit", wide / 3);
        let right = cut.iter().map(|g| g.x + g.w).fold(0.0, f32::max);
        assert!(!cut.is_empty() && right <= (wide / 3) as f32 + 1.0, "right edge {right}");
        assert!(f.layout("x", 1).is_empty(), "nothing fits");
    }
}
