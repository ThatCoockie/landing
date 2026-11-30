//! Tastatur und Maus (PS/2 ueber den i8042-Controller; Laptop-Tastaturen und
//! Touchpads haengen bei Geraeten dieser Generation meist genau dort).
//!
//! Die Interrupt-Routinen machen absichtlich fast nichts: Byte lesen, in einen
//! Ringpuffer legen, fertig. Ausgewertet wird spaeter in der Hauptschleife.

use crate::arch::{inb, outb};
use core::cell::UnsafeCell;
use core::sync::atomic::{AtomicUsize, Ordering};

// ---------------------------------------------------------------------------
// Ringpuffer: Interrupt schreibt, Hauptschleife liest (ein Kern, ein Leser).
// ---------------------------------------------------------------------------

const QUEUE: usize = 1024;

struct Ring(UnsafeCell<[u16; QUEUE]>);
unsafe impl Sync for Ring {}

static RING: Ring = Ring(UnsafeCell::new([0; QUEUE]));
static HEAD: AtomicUsize = AtomicUsize::new(0);
static TAIL: AtomicUsize = AtomicUsize::new(0);

const FROM_MOUSE: u16 = 0x100;

fn push(v: u16) {
    let head = HEAD.load(Ordering::Relaxed);
    let next = (head + 1) % QUEUE;
    if next == TAIL.load(Ordering::Acquire) {
        return; // voll: Eingabe verwerfen statt abzustuerzen
    }
    unsafe { (*RING.0.get())[head] = v };
    HEAD.store(next, Ordering::Release);
}

/// Naechstes Rohbyte: (von_der_Maus, Byte)
pub fn pop() -> Option<(bool, u8)> {
    let tail = TAIL.load(Ordering::Relaxed);
    if tail == HEAD.load(Ordering::Acquire) {
        return None;
    }
    let v = unsafe { (*RING.0.get())[tail] };
    TAIL.store((tail + 1) % QUEUE, Ordering::Release);
    Some((v & FROM_MOUSE != 0, v as u8))
}

pub fn is_empty() -> bool {
    TAIL.load(Ordering::Acquire) == HEAD.load(Ordering::Acquire)
}

/// Liest ein Byte und ordnet es anhand des Statusregisters (Bit 5 = Maus)
/// dem richtigen Geraet zu.
fn read_byte() {
    let status = inb(0x64);
    if status & 0x01 == 0 {
        return;
    }
    let byte = inb(0x60) as u16;
    push(if status & 0x20 != 0 { FROM_MOUSE | byte } else { byte });
}

pub fn irq_keyboard() {
    read_byte();
}

pub fn irq_mouse() {
    read_byte();
}

// ---------------------------------------------------------------------------
// i8042-Controller einrichten
// ---------------------------------------------------------------------------

fn wait_write() {
    for _ in 0..100_000 {
        if inb(0x64) & 0x02 == 0 {
            return;
        }
    }
}

fn read_data() -> Option<u8> {
    for _ in 0..100_000 {
        if inb(0x64) & 0x01 != 0 {
            return Some(inb(0x60));
        }
    }
    None
}

fn command(c: u8) {
    wait_write();
    outb(0x64, c);
}

fn write_data(d: u8) {
    wait_write();
    outb(0x60, d);
}

fn mouse_command(c: u8) -> bool {
    command(0xD4);
    write_data(c);
    read_data() == Some(0xFA)
}

fn flush() {
    for _ in 0..64 {
        if inb(0x64) & 0x01 == 0 {
            break;
        }
        inb(0x60);
    }
}

pub fn init() {
    command(0xAD); // Tastatur kurz abschalten
    command(0xA7); // Maus kurz abschalten
    flush();

    command(0x20);
    let mut config = read_data().unwrap_or(0);
    config |= 0b0000_0011; // Interrupts fuer Tastatur und Maus
    config &= !0b0011_0000; // Takt fuer beide Anschluesse an
    config |= 0b0100_0000; // Uebersetzung in Scancode-Satz 1
    command(0x60);
    write_data(config);

    command(0xAE);
    command(0xA8);

    let ok_defaults = mouse_command(0xF6);
    let ok_stream = mouse_command(0xF4);
    if !(ok_defaults && ok_stream) {
        crate::kprintln!("Hinweis: Maus antwortet nicht wie erwartet.");
    }
    write_data(0xF4); // Tastatur: Senden einschalten
    read_data();
    flush();
}

// ---------------------------------------------------------------------------
// Rohbytes in Ereignisse uebersetzen
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq)]
pub enum Special {
    Backspace,
    Enter,
    Tab,
    Escape,
    Left,
    Right,
    Up,
    Down,
    Delete,
}

#[derive(Clone, Copy)]
pub enum Event {
    Char(char),
    Key(Special),
    Mouse { dx: i32, dy: i32, buttons: u8 },
}

pub struct Decoder {
    extended: bool,
    left_shift: bool,
    right_shift: bool,
    alt_gr: bool,
    caps_lock: bool,
    mouse: [u8; 3],
    mouse_index: usize,
}

impl Decoder {
    pub const fn new() -> Self {
        Self {
            extended: false,
            left_shift: false,
            right_shift: false,
            alt_gr: false,
            caps_lock: false,
            mouse: [0; 3],
            mouse_index: 0,
        }
    }

    pub fn feed(&mut self, from_mouse: bool, byte: u8) -> Option<Event> {
        if from_mouse {
            self.mouse_byte(byte)
        } else {
            self.key_byte(byte)
        }
    }

    fn mouse_byte(&mut self, b: u8) -> Option<Event> {
        // Das erste Byte eines Pakets hat immer Bit 3 gesetzt und (praktisch nie)
        // Ueberlauf-Bits. So erkennen wir den Paketanfang und verwerfen
        // Fremdbytes wie Bestaetigungen (0xFA) - sonst geraet alles aus dem Takt.
        if self.mouse_index == 0 && (b & 0x08 == 0 || b & 0xC0 != 0) {
            return None;
        }
        self.mouse[self.mouse_index] = b;
        self.mouse_index += 1;
        if self.mouse_index < 3 {
            return None;
        }
        self.mouse_index = 0;
        let flags = self.mouse[0] as i32;
        if flags & 0xC0 != 0 {
            return None; // Ueberlauf: Paket verwerfen
        }
        let dx = self.mouse[1] as i32 - ((flags << 4) & 0x100);
        let dy = self.mouse[2] as i32 - ((flags << 3) & 0x100);
        Some(Event::Mouse { dx, dy, buttons: (flags & 0x07) as u8 })
    }

    fn key_byte(&mut self, b: u8) -> Option<Event> {
        if b == 0xE0 {
            self.extended = true;
            return None;
        }
        let extended = core::mem::replace(&mut self.extended, false);
        let released = b & 0x80 != 0;
        let code = b & 0x7F;

        if extended {
            if code == 0x38 {
                self.alt_gr = !released;
            }
            if released {
                return None;
            }
            return match code {
                0x48 => Some(Event::Key(Special::Up)),
                0x50 => Some(Event::Key(Special::Down)),
                0x4B => Some(Event::Key(Special::Left)),
                0x4D => Some(Event::Key(Special::Right)),
                0x53 => Some(Event::Key(Special::Delete)),
                0x1C => Some(Event::Key(Special::Enter)),
                0x35 => Some(Event::Char('/')),
                _ => None,
            };
        }

        match code {
            0x2A => {
                self.left_shift = !released;
                return None;
            }
            0x36 => {
                self.right_shift = !released;
                return None;
            }
            0x3A => {
                if !released {
                    self.caps_lock = !self.caps_lock;
                }
                return None;
            }
            _ => {}
        }
        if released {
            return None;
        }
        match code {
            0x01 => return Some(Event::Key(Special::Escape)),
            0x0E => return Some(Event::Key(Special::Backspace)),
            0x0F => return Some(Event::Key(Special::Tab)),
            0x1C => return Some(Event::Key(Special::Enter)),
            _ => {}
        }
        let shift = self.left_shift || self.right_shift;
        german_layout(code, shift, self.alt_gr, self.caps_lock).map(Event::Char)
    }
}

/// Deutsches Tastaturlayout (QWERTZ).
fn german_layout(code: u8, shift: bool, alt_gr: bool, caps: bool) -> Option<char> {
    if alt_gr {
        return Some(match code {
            0x03 => '²',
            0x04 => '³',
            0x08 => '{',
            0x09 => '[',
            0x0A => ']',
            0x0B => '}',
            0x0C => '\\',
            0x10 => '@',
            0x12 => '€',
            0x1B => '~',
            0x32 => 'µ',
            0x56 => '|',
            _ => return None,
        });
    }
    let (lower, upper) = match code {
        0x02 => ('1', '!'),
        0x03 => ('2', '"'),
        0x04 => ('3', '§'),
        0x05 => ('4', '$'),
        0x06 => ('5', '%'),
        0x07 => ('6', '&'),
        0x08 => ('7', '/'),
        0x09 => ('8', '('),
        0x0A => ('9', ')'),
        0x0B => ('0', '='),
        0x0C => ('ß', '?'),
        0x0D => ('´', '`'),
        0x10 => ('q', 'Q'),
        0x11 => ('w', 'W'),
        0x12 => ('e', 'E'),
        0x13 => ('r', 'R'),
        0x14 => ('t', 'T'),
        0x15 => ('z', 'Z'),
        0x16 => ('u', 'U'),
        0x17 => ('i', 'I'),
        0x18 => ('o', 'O'),
        0x19 => ('p', 'P'),
        0x1A => ('ü', 'Ü'),
        0x1B => ('+', '*'),
        0x1E => ('a', 'A'),
        0x1F => ('s', 'S'),
        0x20 => ('d', 'D'),
        0x21 => ('f', 'F'),
        0x22 => ('g', 'G'),
        0x23 => ('h', 'H'),
        0x24 => ('j', 'J'),
        0x25 => ('k', 'K'),
        0x26 => ('l', 'L'),
        0x27 => ('ö', 'Ö'),
        0x28 => ('ä', 'Ä'),
        0x29 => ('^', '°'),
        0x2B => ('#', '\''),
        0x2C => ('y', 'Y'),
        0x2D => ('x', 'X'),
        0x2E => ('c', 'C'),
        0x2F => ('v', 'V'),
        0x30 => ('b', 'B'),
        0x31 => ('n', 'N'),
        0x32 => ('m', 'M'),
        0x33 => (',', ';'),
        0x34 => ('.', ':'),
        0x35 => ('-', '_'),
        0x37 => ('*', '*'),
        0x39 => (' ', ' '),
        0x56 => ('<', '>'),
        _ => return None,
    };
    let is_letter = lower.is_ascii_alphabetic() || matches!(lower, 'ä' | 'ö' | 'ü');
    let use_upper = if is_letter { shift ^ caps } else { shift };
    Some(if use_upper { upper } else { lower })
}
