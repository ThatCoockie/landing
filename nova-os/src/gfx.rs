//! Zeichenfunktionen: Rechtecke mit runden, geglaetteten Ecken, Verlaeufe,
//! weiche Schatten und Text. Alles wird auf einen Ausschnitt ("clip")
//! begrenzt, damit nur der geaenderte Bereich Rechenzeit kostet.

use crate::font::Font;
use crate::util::isqrt;

#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub const EMPTY: Rect = Rect { x: 0, y: 0, w: 0, h: 0 };

    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Rect {
        Rect { x, y, w, h }
    }
    pub fn right(&self) -> i32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> i32 {
        self.y + self.h
    }
    pub fn is_empty(&self) -> bool {
        self.w <= 0 || self.h <= 0
    }
    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }
    pub fn intersect(&self, o: Rect) -> Rect {
        let x = self.x.max(o.x);
        let y = self.y.max(o.y);
        let r = self.right().min(o.right());
        let b = self.bottom().min(o.bottom());
        if r <= x || b <= y {
            Rect::EMPTY
        } else {
            Rect::new(x, y, r - x, b - y)
        }
    }
    pub fn union(&self, o: Rect) -> Rect {
        if self.is_empty() {
            return o;
        }
        if o.is_empty() {
            return *self;
        }
        let x = self.x.min(o.x);
        let y = self.y.min(o.y);
        Rect::new(x, y, self.right().max(o.right()) - x, self.bottom().max(o.bottom()) - y)
    }
    pub fn expand(&self, n: i32) -> Rect {
        Rect::new(self.x - n, self.y - n, self.w + 2 * n, self.h + 2 * n)
    }
}

pub const fn rgb(r: u32, g: u32, b: u32) -> u32 {
    (r << 16) | (g << 8) | b
}

/// Mischt `src` mit Deckkraft `a` (0..=256) ueber `dst`.
#[inline(always)]
pub fn blend(dst: u32, src: u32, a: u32) -> u32 {
    if a >= 256 {
        return src;
    }
    if a == 0 {
        return dst;
    }
    let ia = 256 - a;
    let rb = (((src & 0xFF00FF) * a + (dst & 0xFF00FF) * ia) >> 8) & 0xFF00FF;
    let g = (((src & 0x00FF00) * a + (dst & 0x00FF00) * ia) >> 8) & 0x00FF00;
    rb | g
}

/// Deckkraft 0..=255 in die interne Skala 0..=256 umrechnen.
#[inline(always)]
pub fn a256(a: u32) -> u32 {
    a + (a >> 7)
}

pub struct Canvas {
    buf: *mut u32,
    pub w: i32,
    pub clip: Rect,
}

impl Canvas {
    pub fn new(buf: *mut u32, w: i32, h: i32, clip: Rect) -> Canvas {
        Canvas { buf, w, clip: clip.intersect(Rect::new(0, 0, w, h)) }
    }

    pub fn visible(&self, r: Rect) -> bool {
        !r.intersect(self.clip).is_empty()
    }

    #[inline(always)]
    fn px(&mut self, x: i32, y: i32) -> &mut u32 {
        unsafe { &mut *self.buf.add((y * self.w + x) as usize) }
    }

    /// Kopiert einen Ausschnitt aus einem gleich grossen Puffer (z. B. Hintergrundbild).
    pub fn copy_from(&mut self, src: *const u32, r: Rect) {
        let a = r.intersect(self.clip);
        if a.is_empty() {
            return;
        }
        for y in a.y..a.bottom() {
            let off = (y * self.w + a.x) as usize;
            unsafe { core::ptr::copy_nonoverlapping(src.add(off), self.buf.add(off), a.w as usize) };
        }
    }

    pub fn fill(&mut self, r: Rect, c: u32, alpha: u32) {
        let a = r.intersect(self.clip);
        let al = a256(alpha);
        for y in a.y..a.bottom() {
            for x in a.x..a.right() {
                let p = self.px(x, y);
                *p = blend(*p, c, al);
            }
        }
    }

    /// Grundform aller runden Elemente: Fuer jeden Pixel liefert `shade` Farbe
    /// und Deckkraft (0..=256); an den Ecken wird zusaetzlich geglaettet.
    pub fn round_shape(&mut self, r: Rect, radius: i32, mut shade: impl FnMut(i32, i32) -> (u32, u32)) {
        let a = r.intersect(self.clip);
        if a.is_empty() {
            return;
        }
        let rad = radius.min(r.w / 2).min(r.h / 2).max(0);
        let r16 = rad * 16;
        for y in a.y..a.bottom() {
            let cy = if y < r.y + rad {
                Some(r.y + rad)
            } else if y >= r.bottom() - rad {
                Some(r.bottom() - rad)
            } else {
                None
            };
            for x in a.x..a.right() {
                let mut coverage = 256u32;
                if let Some(cy) = cy {
                    let cx = if x < r.x + rad {
                        Some(r.x + rad)
                    } else if x >= r.right() - rad {
                        Some(r.right() - rad)
                    } else {
                        None
                    };
                    if let Some(cx) = cx {
                        let dx = x * 16 + 8 - cx * 16;
                        let dy = y * 16 + 8 - cy * 16;
                        let dist = isqrt((dx * dx + dy * dy) as u32) as i32;
                        let c = (r16 - dist + 8).clamp(0, 16);
                        if c == 0 {
                            continue;
                        }
                        coverage = (c * 16) as u32;
                    }
                }
                let (color, alpha) = shade(x, y);
                let p = self.px(x, y);
                *p = blend(*p, color, (alpha * coverage) >> 8);
            }
        }
    }

    pub fn round_rect(&mut self, r: Rect, radius: i32, c: u32, alpha: u32) {
        let al = a256(alpha);
        self.round_shape(r, radius, |_, _| (c, al));
    }

    pub fn round_gradient(&mut self, r: Rect, radius: i32, top: u32, bottom: u32) {
        let h = r.h.max(1);
        self.round_shape(r, radius, |_, y| (blend(top, bottom, (((y - r.y) * 256) / h) as u32), 256));
    }

    pub fn circle(&mut self, cx: i32, cy: i32, radius: i32, c: u32, alpha: u32) {
        self.round_rect(Rect::new(cx - radius, cy - radius, radius * 2, radius * 2), radius, c, alpha);
    }

    /// Weicher Schlagschatten unter einem abgerundeten Rechteck.
    pub fn shadow(&mut self, r: Rect, radius: i32, spread: i32, offset_y: i32, max_alpha: u32) {
        let s = Rect::new(r.x, r.y + offset_y, r.w, r.h);
        let area = s.expand(spread).intersect(self.clip);
        if area.is_empty() {
            return;
        }
        let inner = Rect::new(r.x + radius, r.y + radius, r.w - 2 * radius, r.h - 2 * radius);
        let (ix0, iy0, ix1, iy1) = (s.x + radius, s.y + radius, s.right() - radius, s.bottom() - radius);
        let spread16 = spread * 16;
        for y in area.y..area.bottom() {
            for x in area.x..area.right() {
                if inner.contains(x, y) {
                    continue; // wird ohnehin vom Fenster ueberdeckt
                }
                let qx = (ix0 - x).max(x - ix1 + 1).max(0) * 16;
                let qy = (iy0 - y).max(y - iy1 + 1).max(0) * 16;
                let d = isqrt((qx * qx + qy * qy) as u32) as i32 - radius * 16;
                let alpha = if d <= 0 {
                    max_alpha
                } else if d >= spread16 {
                    continue;
                } else {
                    let t = (spread16 - d) as u32 * 256 / spread16 as u32;
                    max_alpha * t * t / 65536
                };
                let p = self.px(x, y);
                *p = blend(*p, 0, alpha);
            }
        }
    }

    /// Schreibt Text ab Position `x` auf der Grundlinie `baseline`.
    /// Gibt die x-Position hinter dem letzten Zeichen zurueck.
    pub fn text(&mut self, x: i32, baseline: i32, s: &str, font: &Font, color: u32) -> i32 {
        let mut pen = x;
        for ch in s.chars() {
            let Some(g) = font.glyph(ch) else { continue };
            let gx = pen + g.x as i32;
            let gy = baseline + g.y as i32;
            let gw = g.w as i32;
            let a = Rect::new(gx, gy, gw, g.h as i32).intersect(self.clip);
            for y in a.y..a.bottom() {
                for x in a.x..a.right() {
                    let cov = font.data[g.off as usize + ((y - gy) * gw + (x - gx)) as usize] as u32;
                    if cov != 0 {
                        let p = self.px(x, y);
                        *p = blend(*p, color, a256(cov));
                    }
                }
            }
            pen += g.adv as i32;
        }
        pen
    }

    pub fn text_centered(&mut self, center_x: i32, baseline: i32, s: &str, font: &Font, color: u32) {
        let w = font.width(s);
        self.text(center_x - w / 2, baseline, s, font, color);
    }
}
