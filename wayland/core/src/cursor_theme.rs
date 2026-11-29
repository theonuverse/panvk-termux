//! The compositor's own pointer images (used when a client sets none, or only a named shape): small black glyphs with a one pixel
//! white halo, drawn on a bitmap, scaled by an integer so they stay sharp at any output scale.

/// A premultiplied BGRA image and the pixel that is the pointer position.
pub struct Image {
    pub w: u32,
    pub h: u32,
    pub hotspot: (i32, i32),
    pub bgra: Vec<u8>,
}

/// The glyphs; `wp_cursor_shape_v1` names map onto them with `kind_of`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Arrow,
    Text,
    Hand,
    Crosshair,
    Horizontal,
    Vertical,
    DiagonalDown,
    DiagonalUp,
    Move,
}

/// `wp_cursor_shape_device_v1.shape` (1 = default) to a glyph.
pub fn kind_of(shape: u32) -> Kind {
    match shape {
        4 | 16 | 17 => Kind::Hand,
        7 | 8 => Kind::Crosshair,
        9 | 10 => Kind::Text,
        13 | 32 => Kind::Move,
        18 | 25 | 26 | 30 => Kind::Horizontal,
        19 | 22 | 27 | 31 => Kind::Vertical,
        20 | 24 | 28 => Kind::DiagonalUp,
        21 | 23 | 29 => Kind::DiagonalDown,
        _ => Kind::Arrow,
    }
}

const SIZE: i32 = 24;

struct Mask(Vec<bool>);

impl Mask {
    fn new() -> Mask {
        Mask(vec![false; (SIZE * SIZE) as usize])
    }
    fn set(&mut self, x: i32, y: i32) {
        if (0..SIZE).contains(&x) && (0..SIZE).contains(&y) {
            self.0[(y * SIZE + x) as usize] = true;
        }
    }
    fn get(&self, x: i32, y: i32) -> bool {
        (0..SIZE).contains(&x) && (0..SIZE).contains(&y) && self.0[(y * SIZE + x) as usize]
    }
    fn rect(&mut self, x: i32, y: i32, w: i32, h: i32) {
        for yy in y..y + h {
            for xx in x..x + w {
                self.set(xx, yy);
            }
        }
    }
    /// A one pixel wide line (Bresenham).
    fn line(&mut self, (mut x0, mut y0): (i32, i32), (x1, y1): (i32, i32)) {
        let (dx, dy) = ((x1 - x0).abs(), -(y1 - y0).abs());
        let (sx, sy) = (if x0 < x1 { 1 } else { -1 }, if y0 < y1 { 1 } else { -1 });
        let mut err = dx + dy;
        loop {
            self.set(x0, y0);
            if (x0, y0) == (x1, y1) {
                break;
            }
            let e2 = 2 * err;
            if e2 >= dy {
                err += dy;
                x0 += sx;
            }
            if e2 <= dx {
                err += dx;
                y0 += sy;
            }
        }
    }
    /// A filled polygon (even-odd rule, pixel centres).
    fn polygon(&mut self, pts: &[(f32, f32)]) {
        for y in 0..SIZE {
            for x in 0..SIZE {
                let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                let mut inside = false;
                let mut j = pts.len() - 1;
                for i in 0..pts.len() {
                    let ((xi, yi), (xj, yj)) = (pts[i], pts[j]);
                    if (yi > py) != (yj > py) && px < (xj - xi) * (py - yi) / (yj - yi) + xi {
                        inside = !inside;
                    }
                    j = i;
                }
                if inside {
                    self.set(x, y);
                }
            }
        }
    }
}

/// The glyph and its hotspot, drawn in a `SIZE` x `SIZE` mask whose (2, 2) is the top-left of the glyph box.
fn glyph(kind: Kind) -> (Mask, (i32, i32)) {
    let mut m = Mask::new();
    let o = 2;
    let hot = match kind {
        Kind::Arrow => {
            let p: Vec<(f32, f32)> = [(0.0, 0.0), (0.0, 16.0), (4.0, 12.5), (7.0, 18.0), (9.5, 17.0), (6.5, 11.5), (12.0, 11.0)].iter().map(|(x, y)| (x + o as f32, y + o as f32)).collect();
            m.polygon(&p);
            (o, o)
        }
        Kind::Text => {
            m.rect(o + 3, o, 5, 1);
            m.rect(o + 3, o + 15, 5, 1);
            m.rect(o + 5, o, 1, 16);
            (o + 5, o + 8)
        }
        Kind::Hand => {
            m.rect(o + 5, o, 2, 10); // index finger
            m.rect(o + 7, o + 6, 2, 5); // middle
            m.rect(o + 9, o + 7, 2, 4); // ring
            m.rect(o + 11, o + 8, 2, 4); // little
            m.rect(o + 3, o + 9, 2, 5); // thumb
            m.rect(o + 3, o + 11, 10, 6); // palm
            (o + 5, o)
        }
        Kind::Crosshair => {
            m.rect(o + 8, o, 1, 6);
            m.rect(o + 8, o + 11, 1, 6);
            m.rect(o, o + 8, 6, 1);
            m.rect(o + 11, o + 8, 6, 1);
            (o + 8, o + 8)
        }
        Kind::Horizontal => {
            m.rect(o + 3, o + 8, 11, 1);
            m.polygon(&[(o as f32, o as f32 + 8.5), (o as f32 + 5.0, o as f32 + 4.0), (o as f32 + 5.0, o as f32 + 13.0)]);
            m.polygon(&[(o as f32 + 17.0, o as f32 + 8.5), (o as f32 + 12.0, o as f32 + 4.0), (o as f32 + 12.0, o as f32 + 13.0)]);
            (o + 8, o + 8)
        }
        Kind::Vertical => {
            m.rect(o + 8, o + 3, 1, 11);
            m.polygon(&[(o as f32 + 8.5, o as f32), (o as f32 + 4.0, o as f32 + 5.0), (o as f32 + 13.0, o as f32 + 5.0)]);
            m.polygon(&[(o as f32 + 8.5, o as f32 + 17.0), (o as f32 + 4.0, o as f32 + 12.0), (o as f32 + 13.0, o as f32 + 12.0)]);
            (o + 8, o + 8)
        }
        Kind::DiagonalDown => {
            m.line((o + 3, o + 3), (o + 14, o + 14));
            m.polygon(&[(o as f32, o as f32), (o as f32 + 7.0, o as f32), (o as f32, o as f32 + 7.0)]);
            m.polygon(&[(o as f32 + 17.0, o as f32 + 17.0), (o as f32 + 10.0, o as f32 + 17.0), (o as f32 + 17.0, o as f32 + 10.0)]);
            (o + 8, o + 8)
        }
        Kind::DiagonalUp => {
            m.line((o + 14, o + 3), (o + 3, o + 14));
            m.polygon(&[(o as f32 + 17.0, o as f32), (o as f32 + 10.0, o as f32), (o as f32 + 17.0, o as f32 + 7.0)]);
            m.polygon(&[(o as f32, o as f32 + 17.0), (o as f32 + 7.0, o as f32 + 17.0), (o as f32, o as f32 + 10.0)]);
            (o + 8, o + 8)
        }
        Kind::Move => {
            m.rect(o + 8, o + 3, 1, 11);
            m.rect(o + 3, o + 8, 11, 1);
            m.polygon(&[(o as f32 + 8.5, o as f32), (o as f32 + 5.0, o as f32 + 4.0), (o as f32 + 12.0, o as f32 + 4.0)]);
            m.polygon(&[(o as f32 + 8.5, o as f32 + 17.0), (o as f32 + 5.0, o as f32 + 13.0), (o as f32 + 12.0, o as f32 + 13.0)]);
            m.polygon(&[(o as f32, o as f32 + 8.5), (o as f32 + 4.0, o as f32 + 5.0), (o as f32 + 4.0, o as f32 + 12.0)]);
            m.polygon(&[(o as f32 + 17.0, o as f32 + 8.5), (o as f32 + 13.0, o as f32 + 5.0), (o as f32 + 13.0, o as f32 + 12.0)]);
            (o + 8, o + 8)
        }
    };
    (m, hot)
}

/// The image of `kind`, every pixel repeated `k` x `k` times.
pub fn image(kind: Kind, k: u32) -> Image {
    let (mask, hot) = glyph(kind);
    let k = k.max(1) as i32;
    let (w, h) = (SIZE * k, SIZE * k);
    let mut bgra = vec![0u8; (w * h * 4) as usize];
    for y in 0..SIZE {
        for x in 0..SIZE {
            // black glyph, white halo one source pixel wide around it (premultiplied, opaque)
            let halo = !mask.get(x, y) && (-1..=1).any(|dy| (-1..=1).any(|dx| mask.get(x + dx, y + dy)));
            let px: Option<[u8; 4]> = if mask.get(x, y) { Some([0, 0, 0, 255]) } else if halo { Some([255, 255, 255, 255]) } else { None };
            let Some(px) = px else { continue };
            for yy in 0..k {
                for xx in 0..k {
                    let i = (((y * k + yy) * w + x * k + xx) * 4) as usize;
                    bgra[i..i + 4].copy_from_slice(&px);
                }
            }
        }
    }
    Image { w: w as u32, h: h as u32, hotspot: (hot.0 * k, hot.1 * k), bgra }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_glyph_has_pixels_and_a_hotspot_on_the_image() {
        for kind in [Kind::Arrow, Kind::Text, Kind::Hand, Kind::Crosshair, Kind::Horizontal, Kind::Vertical, Kind::DiagonalDown, Kind::DiagonalUp, Kind::Move] {
            let img = image(kind, 2);
            assert!(img.bgra.chunks(4).filter(|p| p[3] != 0).count() > 20, "{kind:?} is drawn");
            assert!((0..img.w as i32).contains(&img.hotspot.0) && (0..img.h as i32).contains(&img.hotspot.1), "{kind:?}");
            // the glyph has a black pixel and a white halo pixel
            assert!(img.bgra.chunks(4).any(|p| p == [0, 0, 0, 255]) && img.bgra.chunks(4).any(|p| p == [255, 255, 255, 255]), "{kind:?}");
        }
    }

    #[test]
    fn the_arrow_tip_is_the_hotspot_and_scaling_repeats_pixels() {
        let one = image(Kind::Arrow, 1);
        let at = |img: &Image, x: i32, y: i32| -> [u8; 4] { let i = ((y as u32 * img.w + x as u32) * 4) as usize; img.bgra[i..i + 4].try_into().unwrap() };
        assert_eq!(at(&one, one.hotspot.0, one.hotspot.1), [0, 0, 0, 255], "the tip is black");
        assert_eq!(at(&one, one.hotspot.0 - 1, one.hotspot.1), [255, 255, 255, 255], "white halo left of it");
        let two = image(Kind::Arrow, 2);
        assert_eq!(two.hotspot, (one.hotspot.0 * 2, one.hotspot.1 * 2));
        assert_eq!(at(&two, two.hotspot.0 + 1, two.hotspot.1 + 1), [0, 0, 0, 255], "the 2x2 block of the tip");
    }

    #[test]
    fn shape_names_map_to_glyphs() {
        assert_eq!(kind_of(1), Kind::Arrow);
        assert_eq!(kind_of(9), Kind::Text);
        assert_eq!(kind_of(4), Kind::Hand);
        assert_eq!(kind_of(26), Kind::Horizontal);
        assert_eq!(kind_of(29), Kind::DiagonalDown);
        assert_eq!(kind_of(999), Kind::Arrow);
    }
}
