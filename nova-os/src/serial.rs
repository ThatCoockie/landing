//! Serielle Schnittstelle (COM1) fuer Diagnosemeldungen.
//! Auf Geraeten ohne seriellen Anschluss laufen die Ausgaben einfach ins Leere.

use crate::arch::{inb, outb};
use core::fmt;

const COM1: u16 = 0x3F8;

pub fn init() {
    outb(COM1 + 1, 0x00); // keine Interrupts
    outb(COM1 + 3, 0x80); // Baudrate setzen
    outb(COM1, 0x03); // 38400 Baud
    outb(COM1 + 1, 0x00);
    outb(COM1 + 3, 0x03); // 8 Bit, keine Paritaet, 1 Stoppbit
    outb(COM1 + 2, 0xC7); // FIFO an
    outb(COM1 + 4, 0x0B);
}

fn put(b: u8) {
    for _ in 0..10_000 {
        if inb(COM1 + 5) & 0x20 != 0 {
            break;
        }
    }
    outb(COM1, b);
}

pub struct Serial;

impl fmt::Write for Serial {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        for b in s.bytes() {
            if b == b'\n' {
                put(b'\r');
            }
            put(b);
        }
        Ok(())
    }
}

#[macro_export]
macro_rules! kprintln {
    ($($t:tt)*) => {{
        use core::fmt::Write;
        let _ = writeln!($crate::serial::Serial, $($t)*);
    }};
}
