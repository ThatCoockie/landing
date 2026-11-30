//! Vorgerenderte, kantengeglaettete Schriften (siehe tools/gen_font.py).

pub use crate::font_data::{BOLD_LARGE, REGULAR, SEMIBOLD};

pub struct Glyph {
    pub cp: u32,
    pub w: u8,
    pub h: u8,
    pub x: i8,
    pub y: i8,
    pub adv: u8,
    pub off: u32,
}

#[allow(dead_code)] // Zeilenmetrik wird fuer mehrzeiligen Text gebraucht
pub struct Font {
    pub ascent: i32,
    pub descent: i32,
    pub data: &'static [u8],
    pub glyphs: &'static [Glyph],
}

impl Font {
    pub fn glyph(&self, c: char) -> Option<&Glyph> {
        let cp = c as u32;
        match self.glyphs.binary_search_by_key(&cp, |g| g.cp) {
            Ok(i) => Some(&self.glyphs[i]),
            Err(_) => self.glyphs.binary_search_by_key(&('?' as u32), |g| g.cp).ok().map(|i| &self.glyphs[i]),
        }
    }

    pub fn width(&self, s: &str) -> i32 {
        s.chars().filter_map(|c| self.glyph(c)).map(|g| g.adv as i32).sum()
    }
}
