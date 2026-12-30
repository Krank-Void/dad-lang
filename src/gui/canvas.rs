//! لوحة رسم بسيطة: ذاكرة RGBA مع بدائيات الرسم.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Color {
    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }
    pub fn from_hex(text: &str) -> Option<Self> {
        let t = text.trim().trim_start_matches('#');
        let parse = |s: &str| u8::from_str_radix(s, 16).ok();
        match t.len() {
            6 => Some(Self::rgba(parse(&t[0..2])?, parse(&t[2..4])?, parse(&t[4..6])?, 255)),
            8 => Some(Self::rgba(parse(&t[0..2])?, parse(&t[2..4])?, parse(&t[4..6])?, parse(&t[6..8])?)),
            _ => None,
        }
    }
    pub fn with_alpha(self, a: u8) -> Self {
        Self { a, ..self }
    }
}

pub struct Canvas {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<u8>,
}

impl Canvas {
    pub fn new(width: usize, height: usize) -> Self {
        Self { width, height, pixels: vec![0; width * height * 4] }
    }

    pub fn resize(&mut self, width: usize, height: usize) {
        if self.width != width || self.height != height {
            self.width = width;
            self.height = height;
            self.pixels = vec![0; width * height * 4];
        }
    }

    pub fn clear(&mut self, color: Color) {
        for chunk in self.pixels.chunks_exact_mut(4) {
            chunk[0] = color.r;
            chunk[1] = color.g;
            chunk[2] = color.b;
            chunk[3] = color.a;
        }
    }

    #[inline]
    fn blend_pixel(&mut self, x: i32, y: i32, color: Color) {
        if x < 0 || y < 0 || x as usize >= self.width || y as usize >= self.height {
            return;
        }
        let i = (y as usize * self.width + x as usize) * 4;
        let src_a = color.a as f32 / 255.0;
        let dst_a = self.pixels[i + 3] as f32 / 255.0;
        let out_a = src_a + dst_a * (1.0 - src_a);
        if out_a <= 0.0 {
            return;
        }
        for c in 0..3 {
            let src = match c {
                0 => color.r,
                1 => color.g,
                _ => color.b,
            } as f32;
            let dst = self.pixels[i + c] as f32;
            let out = (src * src_a + dst * dst_a * (1.0 - src_a)) / out_a;
            self.pixels[i + c] = out.round().clamp(0.0, 255.0) as u8;
        }
        self.pixels[i + 3] = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
    }

    /// مستطيل بزوايا دائرية، مع تدرج لوني اختياري من أعلى إلى أسفل.
    #[allow(clippy::too_many_arguments)]
    pub fn rounded_rect(&mut self, x: f32, y: f32, w: f32, h: f32, radius: f32, top: Color, bottom: Color) {
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        let r = radius.max(0.0).min(w / 2.0).min(h / 2.0);
        let x0 = x.floor() as i32;
        let y0 = y.floor() as i32;
        let x1 = (x + w).ceil() as i32;
        let y1 = (y + h).ceil() as i32;
        for py in y0..y1 {
            let t = ((py as f32 + 0.5 - y) / h).clamp(0.0, 1.0);
            let color = Color::rgba(
                (top.r as f32 + (bottom.r as f32 - top.r as f32) * t) as u8,
                (top.g as f32 + (bottom.g as f32 - top.g as f32) * t) as u8,
                (top.b as f32 + (bottom.b as f32 - top.b as f32) * t) as u8,
                (top.a as f32 + (bottom.a as f32 - top.a as f32) * t) as u8,
            );
            for px in x0..x1 {
                if inside_rounded(px as f32 + 0.5, py as f32 + 0.5, x, y, w, h, r) {
                    self.blend_pixel(px, py, color);
                }
            }
        }
    }

    /// إطار بزوايا دائرية بسماكة محددة.
    #[allow(clippy::too_many_arguments)]
    pub fn rounded_stroke(&mut self, x: f32, y: f32, w: f32, h: f32, radius: f32, thickness: f32, color: Color) {
        let r = radius.max(0.0).min(w / 2.0).min(h / 2.0);
        let x0 = x.floor() as i32;
        let y0 = y.floor() as i32;
        let x1 = (x + w).ceil() as i32;
        let y1 = (y + h).ceil() as i32;
        for py in y0..y1 {
            for px in x0..x1 {
                let cx = px as f32 + 0.5;
                let cy = py as f32 + 0.5;
                let outer = inside_rounded(cx, cy, x, y, w, h, r);
                let inner = inside_rounded(
                    cx,
                    cy,
                    x + thickness,
                    y + thickness,
                    w - thickness * 2.0,
                    h - thickness * 2.0,
                    (r - thickness).max(0.0),
                );
                if outer && !inner {
                    self.blend_pixel(px, py, color);
                }
            }
        }
    }
}

fn inside_rounded(px: f32, py: f32, x: f32, y: f32, w: f32, h: f32, r: f32) -> bool {
    if px < x || py < y || px > x + w || py > y + h {
        return false;
    }
    if r <= 0.0 {
        return true;
    }
    let cx = px.clamp(x + r, x + w - r);
    let cy = py.clamp(y + r, y + h - r);
    let dx = px - cx;
    let dy = py - cy;
    dx * dx + dy * dy <= r * r
}
