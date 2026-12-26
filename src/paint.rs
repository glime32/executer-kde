// Small software painter: rounded boxes, hard shadows, the star of Stylus Magique, text.
// Pixels are premultiplied A,R,G,B in one u32, the layout wl_shm calls ARGB8888.
use std::fs;

use ab_glyph::{point, Font, FontVec, PxScale, ScaleFont};
use ab_glyph_rasterizer::Rasterizer;

use crate::theme::{teinte, TELLE_QUELLE};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Area {
    pub fn inset(self, by: f32) -> Area {
        Area { x: self.x + by, y: self.y + by, w: self.w - 2.0 * by, h: self.h - 2.0 * by }
    }

    pub fn shifted(self, dx: f32, dy: f32) -> Area {
        Area { x: self.x + dx, y: self.y + dy, ..self }
    }

    /// Scaled by `k` with every edge on a whole pixel, or borders look soft at 1.6.
    pub fn snapped(self, k: f32) -> Area {
        let (left, top) = ((self.x * k).round(), (self.y * k).round());
        Area { x: left, y: top, w: ((self.x + self.w) * k).round() - left, h: ((self.y + self.h) * k).round() - top }
    }
}

/// Share of the pixel centred on (px, py) that a rounded box covers.
fn coverage(px: f32, py: f32, a: Area, radius: f32) -> f32 {
    let qx = (px - a.x - a.w / 2.0).abs() - (a.w / 2.0 - radius);
    let qy = (py - a.y - a.h / 2.0).abs() - (a.h / 2.0 - radius);
    if qx <= -1.0 - radius && qy <= -1.0 - radius {
        return 1.0;
    }
    let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
    let distance = outside + qx.max(qy).min(0.0) - radius;
    (0.5 - distance).clamp(0.0, 1.0)
}

pub struct Face {
    font: FontVec,
}

impl Face {
    /// The first file that opens.
    pub fn open(paths: &[&str]) -> Option<Face> {
        paths.iter().find_map(|p| FontVec::try_from_vec(fs::read(p).ok()?).ok()).map(|font| Face { font })
    }

    // CSS sizes count the em, ab_glyph counts ascent to descent
    fn scale(&self, size: f32) -> PxScale {
        PxScale::from(size * self.font.height_unscaled() / self.font.units_per_em().unwrap_or(1000.0))
    }

    fn lay(&self, size: f32, x: f32, baseline: f32, text: &str, mut each: impl FnMut(ab_glyph::Glyph)) -> f32 {
        let scale = self.scale(size);
        let scaled = self.font.as_scaled(scale);
        let mut pen = x;
        let mut last = None;
        for c in text.chars() {
            let id = scaled.glyph_id(c);
            if let Some(prev) = last {
                pen += scaled.kern(prev, id);
            }
            each(id.with_scale_and_position(scale, point(pen, baseline)));
            pen += scaled.h_advance(id);
            last = Some(id);
        }
        pen
    }

    pub fn width(&self, size: f32, text: &str) -> f32 {
        self.lay(size, 0.0, 0.0, text, |_| {})
    }

    /// Where the baseline falls in a line box that starts at `top`, the way CSS centres it.
    pub fn baseline(&self, size: f32, top: f32, line_height: f32) -> f32 {
        let scaled = self.font.as_scaled(self.scale(size));
        top + (line_height - (scaled.ascent() - scaled.descent())) / 2.0 + scaled.ascent()
    }
}

pub struct Canvas {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<u32>,
    clip: (i32, i32),
}

impl Canvas {
    pub fn new(width: usize, height: usize) -> Canvas {
        Canvas { width, height, pixels: vec![0; width * height], clip: (0, width as i32) }
    }

    pub fn clear(&mut self) {
        self.pixels.fill(0);
    }

    /// Only the columns from `left` to `right` get paint until `unclip`.
    pub fn clip(&mut self, left: f32, right: f32) {
        self.clip = (left.round() as i32, right.round() as i32);
    }

    pub fn unclip(&mut self) {
        self.clip = (0, self.width as i32);
    }

    fn blend(&mut self, x: i32, y: i32, rgb: u32, alpha: f32) {
        if alpha <= 0.0 || x < self.clip.0 || x >= self.clip.1 || y < 0 || y as usize >= self.height {
            return;
        }
        let rgb = teinte(rgb);
        let a = (alpha.min(1.0) * 255.0 + 0.5) as u32;
        let keep = 255 - a;
        let at = y as usize * self.width + x as usize;
        let under = self.pixels[at];
        let channel = |shift: u32| (((rgb >> shift) & 0xff) * a + ((under >> shift) & 0xff) * keep + 127) / 255;
        let opacity = a + ((under >> 24) * keep + 127) / 255;
        self.pixels[at] = opacity << 24 | channel(16) << 16 | channel(8) << 8 | channel(0);
    }

    fn rows(&self, a: Area) -> (i32, i32, i32, i32) {
        (
            a.x.floor().max(0.0) as i32,
            (a.x + a.w).ceil().min(self.width as f32) as i32,
            a.y.floor().max(0.0) as i32,
            (a.y + a.h).ceil().min(self.height as f32) as i32,
        )
    }

    pub fn rounded(&mut self, a: Area, radius: f32, rgb: u32, alpha: f32) {
        let (x0, x1, y0, y1) = self.rows(a);
        for y in y0..y1 {
            for x in x0..x1 {
                let c = coverage(x as f32 + 0.5, y as f32 + 0.5, a, radius);
                self.blend(x, y, rgb, c * alpha);
            }
        }
    }

    /// Hard shadow of `body`: painted where `shadow` is and `body` is not, as a box-shadow
    /// never shows under its own box.
    pub fn relief(&mut self, shadow: Area, body: Area, radius: f32, rgb: u32, alpha: f32) {
        let (x0, x1, y0, y1) = self.rows(shadow);
        for y in y0..y1 {
            for x in x0..x1 {
                let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                let c = coverage(px, py, shadow, radius) * (1.0 - coverage(px, py, body, radius));
                self.blend(x, y, rgb, c * alpha);
            }
        }
    }

    /// The four-point star of Stylus Magique, `size` wide, top-left corner at (x, y).
    pub fn star(&mut self, x: f32, y: f32, size: f32, rgb: u32, alpha: f32) {
        let side = size.ceil() as usize + 2;
        let (left, top) = (x.floor(), y.floor());
        let k = size / 24.0;
        let p = |sx: f32, sy: f32| ab_glyph_rasterizer::point(sx * k + x - left, sy * k + y - top);
        let mut shape = Rasterizer::new(side, side);
        shape.draw_cubic(p(12.0, 0.0), p(12.75, 6.6), p(17.4, 11.25), p(24.0, 12.0));
        shape.draw_cubic(p(24.0, 12.0), p(17.4, 12.75), p(12.75, 17.4), p(12.0, 24.0));
        shape.draw_cubic(p(12.0, 24.0), p(11.25, 17.4), p(6.6, 12.75), p(0.0, 12.0));
        shape.draw_cubic(p(0.0, 12.0), p(6.6, 11.25), p(11.25, 6.6), p(12.0, 0.0));
        shape.for_each_pixel_2d(|sx, sy, c| self.blend(left as i32 + sx as i32, top as i32 + sy as i32, rgb, c.min(1.0) * alpha));
    }

    /// Draws from `x` on the given baseline and returns where the text ends.
    pub fn text(&mut self, face: &Face, size: f32, x: f32, baseline: f32, rgb: u32, text: &str) -> f32 {
        face.lay(size, x, baseline, text, |glyph| {
            if let Some(outline) = face.font.outline_glyph(glyph) {
                let bounds = outline.px_bounds();
                let (left, top) = (bounds.min.x as i32, bounds.min.y as i32);
                outline.draw(|gx, gy, c| self.blend(left + gx as i32, top + gy as i32, rgb | TELLE_QUELLE, c.min(1.0)));
            }
        })
    }

    /// `src` laid over this canvas, its top-left corner at (x, y).
    pub fn paste(&mut self, src: &Canvas, x: i32, y: i32) {
        // by whole rows: this runs for every frame of the animation
        let (from, to) = ((-x).max(0) as usize, x.max(0) as usize);
        if from >= src.width || to >= self.width {
            return;
        }
        let n = (src.width - from).min(self.width - to);
        for (sy, row) in src.pixels.chunks_exact(src.width).enumerate() {
            let ty = y + sy as i32;
            if ty < 0 || ty as usize >= self.height {
                continue;
            }
            let at = ty as usize * self.width + to;
            for (under, &p) in self.pixels[at..at + n].iter_mut().zip(&row[from..from + n]) {
                let keep = 255 - (p >> 24);
                if keep == 0 || *under == 0 {
                    *under = p;
                } else if keep < 255 {
                    let mix = |shift: u32| ((p >> shift) & 0xff) + (((*under >> shift) & 0xff) * keep + 127) / 255;
                    *under = mix(24) << 24 | mix(16) << 16 | mix(8) << 8 | mix(0);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn box_covers_its_inside_and_nothing_else() {
        let a = Area { x: 10.0, y: 10.0, w: 40.0, h: 20.0 };
        assert_eq!(coverage(30.5, 20.5, a, 6.0), 1.0);
        assert_eq!(coverage(5.5, 20.5, a, 6.0), 0.0);
        assert!(coverage(10.5, 10.5, a, 6.0) < 0.1);
    }

    #[test]
    fn clip_keeps_paint_inside() {
        let mut c = Canvas::new(10, 2);
        c.clip(3.0, 6.0);
        c.rounded(Area { x: 0.0, y: 0.0, w: 10.0, h: 2.0 }, 0.0, 0xffffff, 1.0);
        c.unclip();
        assert_eq!(c.pixels[2], 0);
        assert_eq!(c.pixels[3] >> 24, 255);
        assert_eq!(c.pixels[5] >> 24, 255);
        assert_eq!(c.pixels[6], 0);
    }

    #[test]
    fn paste_lays_over() {
        let mut top = Canvas::new(2, 1);
        top.rounded(Area { x: 0.0, y: 0.0, w: 1.0, h: 1.0 }, 0.0, 0xff0000, 1.0);
        let mut c = Canvas::new(4, 1);
        c.rounded(Area { x: 0.0, y: 0.0, w: 4.0, h: 1.0 }, 0.0, 0x0000ff, 1.0);
        c.paste(&top, 1, 0);
        assert_eq!(c.pixels[1], 0xffff0000);
        assert_eq!(c.pixels[2], 0xff0000ff);
    }

    #[test]
    fn paste_is_cut_at_the_edges() {
        let mut top = Canvas::new(3, 2);
        top.pixels = vec![0xff000001, 0xff000002, 0xff000003, 0xff000004, 0xff000005, 0xff000006];
        let mut c = Canvas::new(3, 2);
        c.paste(&top, -1, 1);
        assert_eq!(c.pixels, [0, 0, 0, 0xff000002, 0xff000003, 0]);
        c.clear();
        c.paste(&top, 2, -1);
        assert_eq!(c.pixels, [0, 0, 0xff000004, 0, 0, 0]);
        c.clear();
        c.paste(&top, 3, 0);
        c.paste(&top, -3, 0);
        assert_eq!(c.pixels, [0; 6]);
    }
}
