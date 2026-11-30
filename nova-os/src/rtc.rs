//! Echtzeituhr (CMOS-RTC). Meldet sich genau einmal pro Sekunde - das ist der
//! einzige regelmaessige Weckruf im ganzen System (fuer die Uhr in der Menueleiste).

use crate::arch::{inb, outb};
use core::sync::atomic::{AtomicBool, Ordering};

static TICK: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Copy, PartialEq, Default)]
pub struct Time {
    pub second: u32,
    pub minute: u32,
    pub hour: u32,
    pub day: u32,
    pub month: u32,
    pub year: u32,
}

fn read_reg(reg: u8) -> u8 {
    outb(0x70, 0x80 | reg);
    inb(0x71)
}

fn write_reg(reg: u8, value: u8) {
    outb(0x70, 0x80 | reg);
    outb(0x71, value);
}

pub fn init() {
    let b = read_reg(0x0B);
    write_reg(0x0B, b | 0x10); // "Aktualisierung fertig"-Interrupt, 1x pro Sekunde
    read_reg(0x0C);
}

pub fn irq() {
    read_reg(0x0C); // bestaetigen, sonst kommt kein weiterer Interrupt
    TICK.store(true, Ordering::Release);
}

pub fn tick_pending() -> bool {
    TICK.load(Ordering::Acquire)
}

pub fn take_tick() -> bool {
    TICK.swap(false, Ordering::AcqRel)
}

fn raw() -> [u8; 6] {
    while read_reg(0x0A) & 0x80 != 0 {}
    [read_reg(0x00), read_reg(0x02), read_reg(0x04), read_reg(0x07), read_reg(0x08), read_reg(0x09)]
}

pub fn now() -> Time {
    let mut a = raw();
    loop {
        let b = raw();
        if a == b {
            break;
        }
        a = b;
    }
    let reg_b = read_reg(0x0B);
    let bcd = reg_b & 0x04 == 0;
    let conv = |v: u8| if bcd { (v & 0x0F) as u32 + ((v >> 4) as u32) * 10 } else { v as u32 };
    let pm = a[2] & 0x80 != 0;
    let mut hour = conv(a[2] & 0x7F);
    if reg_b & 0x02 == 0 {
        hour %= 12;
        if pm {
            hour += 12;
        }
    }
    Time {
        second: conv(a[0]),
        minute: conv(a[1]),
        hour,
        day: conv(a[3]),
        month: conv(a[4]),
        year: 2000 + conv(a[5]),
    }
}

/// Wochentag (0 = Sonntag) nach Sakamoto.
pub fn weekday(t: &Time) -> usize {
    const T: [u32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let y = if t.month < 3 { t.year - 1 } else { t.year };
    ((y + y / 4 - y / 100 + y / 400 + T[(t.month as usize).clamp(1, 12) - 1] + t.day) % 7) as usize
}
