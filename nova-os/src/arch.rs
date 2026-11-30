//! Prozessornahe Funktionen (x86_64): Ports, Interrupt-Tabelle, Interrupt-Controller.

use core::arch::{asm, global_asm};
use core::ptr::addr_of;

// ---------------------------------------------------------------------------
// I/O-Ports
// ---------------------------------------------------------------------------

#[inline]
pub fn outb(port: u16, value: u8) {
    unsafe { asm!("out dx, al", in("dx") port, in("al") value, options(nomem, nostack, preserves_flags)) }
}

#[inline]
pub fn inb(port: u16) -> u8 {
    let v: u8;
    unsafe { asm!("in al, dx", out("al") v, in("dx") port, options(nomem, nostack, preserves_flags)) }
    v
}

#[inline]
pub fn outl(port: u16, value: u32) {
    unsafe { asm!("out dx, eax", in("dx") port, in("eax") value, options(nomem, nostack, preserves_flags)) }
}

#[inline]
pub fn inl(port: u16) -> u32 {
    let v: u32;
    unsafe { asm!("in eax, dx", out("eax") v, in("dx") port, options(nomem, nostack, preserves_flags)) }
    v
}

#[inline]
pub fn io_wait() {
    outb(0x80, 0);
}

// ---------------------------------------------------------------------------
// CPU-Zustand
// ---------------------------------------------------------------------------

pub fn enable_interrupts() {
    unsafe { asm!("sti", options(nomem, nostack)) }
}

pub fn disable_interrupts() {
    unsafe { asm!("cli", options(nomem, nostack)) }
}

pub fn halt_forever() -> ! {
    loop {
        unsafe { asm!("cli; hlt", options(nomem, nostack)) }
    }
}

/// Legt die CPU schlafen, bis der naechste Interrupt kommt - aber nur, wenn
/// `idle()` wahr ist. Das Pruefen geschieht bei gesperrten Interrupts, damit
/// kein Ereignis zwischen Pruefung und Schlafen verloren geht ("sti; hlt"
/// ist atomar, weil `sti` erst nach dem folgenden Befehl wirkt).
pub fn sleep_until_interrupt(idle: impl Fn() -> bool) {
    unsafe {
        asm!("cli", options(nomem, nostack));
        if idle() {
            asm!("sti; hlt", options(nomem, nostack));
        } else {
            asm!("sti", options(nomem, nostack));
        }
    }
}

// ---------------------------------------------------------------------------
// Interrupt-Einsprungpunkte (in Assembler, damit stabiles Rust genuegt)
// ---------------------------------------------------------------------------

global_asm!(
    r#"
.macro ISR_NOERR n
isr\n:
    push 0
    push \n
    jmp isr_common
.endm

.macro ISR_ERR n
isr\n:
    push \n
    jmp isr_common
.endm

.section .text
.irp n, 0,1,2,3,4,5,6,7,9,15,16,18,19,20,22,23,24,25,26,27,28,31
ISR_NOERR \n
.endr
.irp n, 8,10,11,12,13,14,17,21,29,30
ISR_ERR \n
.endr
.irp n, 32,33,34,35,36,37,38,39,40,41,42,43,44,45,46,47
ISR_NOERR \n
.endr

isr_common:
    push rax
    push rcx
    push rdx
    push rsi
    push rdi
    push r8
    push r9
    push r10
    push r11
    mov rdi, rsp
    cld
    call isr_dispatch
    pop r11
    pop r10
    pop r9
    pop r8
    pop rdi
    pop rsi
    pop rdx
    pop rcx
    pop rax
    add rsp, 16
    iretq

.section .rodata
.balign 8
.global isr_table
isr_table:
.irp n, 0,1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17,18,19,20,21,22,23,24,25,26,27,28,29,30,31,32,33,34,35,36,37,38,39,40,41,42,43,44,45,46,47
    .quad isr\n
.endr
.section .text
"#
);

extern "C" {
    static isr_table: [u64; 48];
}

#[repr(C)]
pub struct Frame {
    r11: u64,
    r10: u64,
    r9: u64,
    r8: u64,
    rdi: u64,
    rsi: u64,
    rdx: u64,
    rcx: u64,
    rax: u64,
    vector: u64,
    error: u64,
    rip: u64,
    cs: u64,
    rflags: u64,
    rsp: u64,
    ss: u64,
}

const EXCEPTIONS: [&str; 32] = [
    "Division durch null", "Debug", "NMI", "Breakpoint", "Ueberlauf", "Bereich ueberschritten",
    "Ungueltiger Befehl", "Kein Koprozessor", "Doppelfehler", "Koprozessor-Segment",
    "Ungueltiges TSS", "Segment fehlt", "Stapelfehler", "Allgemeiner Schutzfehler",
    "Seitenfehler", "Reserviert", "x87-Fehler", "Ausrichtung", "Maschinenfehler", "SIMD-Fehler",
    "Virtualisierung", "Control Protection", "Reserviert", "Reserviert", "Reserviert",
    "Reserviert", "Reserviert", "Reserviert", "Hypervisor", "VMM", "Sicherheit", "Reserviert",
];

#[no_mangle]
extern "C" fn isr_dispatch(frame: &mut Frame) {
    let v = frame.vector as u8;
    if v < 32 {
        let cr2: u64;
        unsafe { asm!("mov {}, cr2", out(reg) cr2, options(nomem, nostack)) };
        panic!(
            "CPU-Ausnahme {} ({}) Fehlercode={:#x} RIP={:#x} CR2={:#x} RSP={:#x}",
            v, EXCEPTIONS[v as usize], frame.error, frame.rip, cr2, frame.rsp
        );
    }
    match v {
        33 => crate::input::irq_keyboard(),
        44 => crate::input::irq_mouse(),
        40 => crate::rtc::irq(),
        39 | 47 => {
            // Moeglicher Schein-Interrupt: pruefen, ob er wirklich anliegt.
            let (port, bit) = if v == 39 { (0x20, 0x80) } else { (0xA0, 0x80) };
            outb(port, 0x0B);
            if inb(port) & bit == 0 {
                if v == 47 {
                    outb(0x20, 0x20);
                }
                return;
            }
        }
        _ => {}
    }
    if v >= 40 {
        outb(0xA0, 0x20);
    }
    outb(0x20, 0x20);
}

// ---------------------------------------------------------------------------
// Interrupt-Tabelle (IDT)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
#[repr(C)]
struct IdtEntry {
    offset_low: u16,
    selector: u16,
    ist: u8,
    attributes: u8,
    offset_mid: u16,
    offset_high: u32,
    reserved: u32,
}

impl IdtEntry {
    const EMPTY: IdtEntry = IdtEntry {
        offset_low: 0,
        selector: 0,
        ist: 0,
        attributes: 0,
        offset_mid: 0,
        offset_high: 0,
        reserved: 0,
    };
}

#[repr(C, packed)]
struct IdtPointer {
    limit: u16,
    base: u64,
}

static mut IDT: [IdtEntry; 256] = [IdtEntry::EMPTY; 256];

pub fn init() {
    let cs: u16;
    unsafe {
        asm!("mov {0:x}, cs", out(reg) cs, options(nomem, nostack));
        let table = &*addr_of!(isr_table);
        let idt = &mut *core::ptr::addr_of_mut!(IDT);
        for (i, &addr) in table.iter().enumerate() {
            idt[i] = IdtEntry {
                offset_low: addr as u16,
                selector: cs,
                ist: 0,
                attributes: 0x8E, // vorhanden, Ring 0, Interrupt-Gate
                offset_mid: (addr >> 16) as u16,
                offset_high: (addr >> 32) as u32,
                reserved: 0,
            };
        }
        let ptr = IdtPointer {
            limit: (core::mem::size_of::<[IdtEntry; 256]>() - 1) as u16,
            base: addr_of!(IDT) as u64,
        };
        asm!("lidt [{}]", in(reg) &ptr, options(readonly, nostack));
    }
    init_pic();
}

/// Klassischer Interrupt-Controller (8259 PIC): auf Vektoren 32-47 verlegen
/// und nur die Interrupts freigeben, die wir wirklich brauchen.
fn init_pic() {
    outb(0x20, 0x11);
    io_wait();
    outb(0xA0, 0x11);
    io_wait();
    outb(0x21, 0x20);
    io_wait();
    outb(0xA1, 0x28);
    io_wait();
    outb(0x21, 0x04);
    io_wait();
    outb(0xA1, 0x02);
    io_wait();
    outb(0x21, 0x01);
    io_wait();
    outb(0xA1, 0x01);
    io_wait();
    // Frei: IRQ1 (Tastatur), IRQ2 (Kaskade), IRQ8 (Uhr), IRQ12 (Maus).
    // Kein Zeitgeber-Interrupt: es gibt keinen "Herzschlag", der die CPU weckt.
    outb(0x21, !((1 << 1) | (1 << 2)));
    outb(0xA1, !((1 << 0) | (1 << 4)));
}
