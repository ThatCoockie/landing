//! Hintergrundbild: ein weicher Farbverlauf, beim Start einmal berechnet.
//! Dazu eine stark weichgezeichnete Kopie fuer den Milchglas-Effekt von
//! Menueleiste und Dock - so kostet der Effekt spaeter keine Rechenzeit.

use crate::gfx::rgb;

struct Blob {
    x: u32, // Position in Promille der Bildschirmbreite/-hoehe
    y: u32,
    radius: u32, // Promille der Breite
    color: u32,
}

const BLOBS: [Blob; 5] = [
    Blob { x: 150, y: 120, radius: 380, color: rgb(70, 160, 255) },
    Blob { x: 820, y: 180, radius: 420, color: rgb(140, 80, 235) },
    Blob { x: 280, y: 780, radius: 380, color: rgb(230, 80, 160) },
    Blob { x: 820, y: 900, radius: 460, color: rgb(255, 150, 70) },
    Blob { x: 520, y: 470, radius: 260, color: rgb(250, 120, 140) },
];

fn channel_mix(a: u32, b: u32, t: u32) -> u32 {
    // t: 0..=1024
    let mut out = 0;
    for shift in [16, 8, 0] {
        let ca = (a >> shift) & 0xFF;
        let cb = (b >> shift) & 0xFF;
        let c = (ca * (1024 - t) + cb * t) / 1024;
        out |= c << shift;
    }
    out
}

pub fn generate(buf: &mut [u32], w: usize, h: usize) {
    let top = rgb(36, 28, 104);
    let bottom = rgb(120, 50, 120);
    for y in 0..h {
        let base = channel_mix(top, bottom, (y * 1024 / h.max(1)) as u32);
        for x in 0..w {
            let mut c = base;
            for b in BLOBS.iter() {
                let bx = (b.x as usize * w / 1000) as i64;
                let by = (b.y as usize * h / 1000) as i64;
                let r = (b.radius as usize * w / 1000) as u64;
                let dx = x as i64 - bx;
                let dy = y as i64 - by;
                let d2 = (dx * dx + dy * dy) as u64;
                let r2 = r * r;
                let k = r2 * 1024 / (r2 + d2); // 1024 in der Mitte, faellt weich ab
                let t = (k * k / 1024) as u32 * 9 / 10;
                c = channel_mix(c, b.color, t);
            }
            // Winziges Rauschen gegen sichtbare Farbstufen
            let n = ((x as u32).wrapping_mul(73856093) ^ (y as u32).wrapping_mul(19349663)) >> 13 & 3;
            let room = (c >> 16) & 0xFF < 255 && (c >> 8) & 0xFF < 255 && c & 0xFF < 255;
            if n == 0 && room {
                c += 0x010101;
            }
            buf[y * w + x] = c;
        }
    }
}

/// Dreifacher Kastenfilter in beide Richtungen (naehert einen Gauss-Filter an).
pub fn blur(buf: &mut [u32], w: usize, h: usize, radius: usize, tmp: &mut [u32]) {
    for _ in 0..3 {
        for y in 0..h {
            let row = &mut buf[y * w..(y + 1) * w];
            tmp[..w].copy_from_slice(row);
            blur_line(&tmp[..w], |i, v| row[i] = v, w, radius);
        }
        for x in 0..w {
            for y in 0..h {
                tmp[y] = buf[y * w + x];
            }
            blur_line(&tmp[..h], |i, v| buf[i * w + x] = v, h, radius);
        }
    }
}

fn blur_line(src: &[u32], mut set: impl FnMut(usize, u32), n: usize, r: usize) {
    let at = |i: isize| -> u32 { src[i.clamp(0, n as isize - 1) as usize] };
    let (mut sr, mut sg, mut sb) = (0u32, 0u32, 0u32);
    for i in -(r as isize)..=(r as isize) {
        let c = at(i);
        sr += (c >> 16) & 0xFF;
        sg += (c >> 8) & 0xFF;
        sb += c & 0xFF;
    }
    let div = (2 * r + 1) as u32;
    for i in 0..n {
        set(i, ((sr / div) << 16) | ((sg / div) << 8) | (sb / div));
        let add = at(i as isize + r as isize + 1);
        let sub = at(i as isize - r as isize);
        sr = sr + ((add >> 16) & 0xFF) - ((sub >> 16) & 0xFF);
        sg = sg + ((add >> 8) & 0xFF) - ((sub >> 8) & 0xFF);
        sb = sb + (add & 0xFF) - (sub & 0xFF);
    }
}
