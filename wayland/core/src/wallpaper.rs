//! The wallpaper: an image behind everything, scaled to cover the screen. The built-in one is generated (a dark gradient with two soft glows), a
//! file (png or jpeg) can be chosen with the config's `wallpaper=<path>`; `wallpaper=off` shows black.

use crate::state::State;

/// BGRA, premultiplied (opaque), `w` x `h`.
pub struct Pixels {
    pub w: u32,
    pub h: u32,
    pub bgra: Vec<u8>,
}

/// The built-in wallpaper: vertical gradient, a violet-blue glow top right, a teal glow bottom left.
pub fn generated(w: u32, h: u32) -> Pixels {
    let mut bgra = Vec::with_capacity((w * h * 4) as usize);
    let glow = |x: f32, y: f32, cx: f32, cy: f32, r: f32| {
        let d = ((x - cx) * (x - cx) + (y - cy) * (y - cy)).sqrt() / r;
        (1.0 - d).clamp(0.0, 1.0).powi(2)
    };
    for yi in 0..h {
        for xi in 0..w {
            let (x, y) = (xi as f32 / w as f32, yi as f32 / h as f32);
            let t = y;
            // base: #1a2e52 -> #080d21
            let mut c = [0x1a as f32 + (0x08 as f32 - 0x1a as f32) * t, 0x2e as f32 + (0x0d as f32 - 0x2e as f32) * t, 0x52 as f32 + (0x21 as f32 - 0x52 as f32) * t];
            let g1 = glow(x, y, 0.85, 0.18, 0.7) * 0.55;
            let g2 = glow(x, y, 0.12, 0.82, 0.65) * 0.38;
            // glow 1: #4a6bff (blue-violet), glow 2: #1fb39a (teal)
            let (v1, v2) = ([0x4a as f32, 0x6b as f32, 0xff as f32], [0x1f as f32, 0xb3 as f32, 0x9a as f32]);
            for i in 0..3 {
                c[i] = c[i] * (1.0 - g1) + v1[i] * g1;
                c[i] = c[i] * (1.0 - g2) + v2[i] * g2;
            }
            // little noise-free dither: a faint diagonal term keeps 8-bit banding from showing
            let d = (((xi + yi) % 4) as f32 - 1.5) * 0.4;
            bgra.extend_from_slice(&[(c[2] + d).clamp(0.0, 255.0) as u8, (c[1] + d).clamp(0.0, 255.0) as u8, (c[0] + d).clamp(0.0, 255.0) as u8, 0xff]);
        }
    }
    Pixels { w, h, bgra }
}

/// An image file (png / jpeg) as pixels; too big images are refused (the texture would be huge).
pub fn from_file(path: &str) -> Result<Pixels, String> {
    let img = image::open(path).map_err(|e| format!("{path}: {e}"))?.to_rgba8();
    let (w, h) = img.dimensions();
    if w == 0 || h == 0 || w > 8192 || h > 8192 {
        return Err(format!("{path}: {w}x{h} is not a usable size"));
    }
    let mut bgra = Vec::with_capacity((w * h * 4) as usize);
    for p in img.pixels() {
        bgra.extend_from_slice(&[p[2], p[1], p[0], 0xff]);
    }
    Ok(Pixels { w, h, bgra })
}

impl State {
    /// `wallpaper:on|off|<path>` from the window-manager commands.
    pub fn set_wallpaper(&mut self, spec: &str) {
        match spec {
            "off" => self.wallpaper = false,
            "on" | "" => {
                self.wallpaper = true;
                self.wallpaper_spec.clear();
            }
            path => {
                self.wallpaper = true;
                self.wallpaper_spec = path.to_string();
            }
        }
        if let (Some((tex, _)), Some(r)) = (self.wall_tex.take(), self.renderer.as_mut()) {
            r.destroy_tex(tex);
        }
        self.dirty = true;
    }

    /// The wallpaper's texture and size, made on first use.
    pub fn wallpaper_texture(&mut self) -> Option<(crate::render::TexId, (u32, u32))> {
        if let Some(t) = self.wall_tex {
            return Some(t);
        }
        let px = if self.wallpaper_spec.is_empty() {
            generated(360, 720)
        } else {
            from_file(&self.wallpaper_spec).unwrap_or_else(|e| {
                log::warn!("wallpaper: {e}; using the built-in one");
                generated(360, 720)
            })
        };
        let r = self.renderer.as_mut()?;
        let tex = r.create_tex(px.w, px.h, true).ok()?;
        r.upload(tex, (px.w * 4) as usize, &px.bgra).ok()?;
        self.wall_tex = Some((tex, (px.w, px.h)));
        self.wall_tex
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_built_in_wallpaper_is_opaque_and_darker_at_the_bottom() {
        let p = generated(36, 72);
        assert_eq!((p.w, p.h, p.bgra.len()), (36, 72, 36 * 72 * 4));
        assert!(p.bgra.chunks(4).all(|px| px[3] == 0xff));
        let lum = |y: usize| { let i = (y * 36 + 18) * 4; p.bgra[i] as u32 + p.bgra[i + 1] as u32 + p.bgra[i + 2] as u32 };
        assert!(lum(2) > lum(70), "the top is lighter than the bottom");
    }

    #[test]
    fn a_png_file_loads_as_bgra_and_a_missing_one_is_an_error() {
        let path = std::env::temp_dir().join(format!("twl-wall-{}.png", std::process::id()));
        let mut img = image::RgbaImage::new(2, 1);
        img.put_pixel(0, 0, image::Rgba([10, 20, 30, 255]));
        img.put_pixel(1, 0, image::Rgba([200, 100, 50, 255]));
        img.save(&path).unwrap();
        let p = from_file(path.to_str().unwrap()).unwrap();
        assert_eq!((p.w, p.h), (2, 1));
        assert_eq!(&p.bgra[..4], &[30, 20, 10, 0xff], "BGRA order");
        assert!(from_file("/nonexistent/wall.png").is_err());
        std::fs::remove_file(path).ok();
    }
}
