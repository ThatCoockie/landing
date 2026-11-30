//! Schnittstelle zum Bootloader Limine (https://github.com/limine-bootloader/limine).
//! Eigene, minimale Umsetzung des Protokolls statt einer Fremdbibliothek.

use core::ptr::{addr_of, null};

const COMMON: [u64; 2] = [0xc7b1dd30df4c8b88, 0x0a82e883a194f07b];

#[used]
#[link_section = ".limine_requests_start"]
static REQUESTS_START: [u64; 4] = [
    0xf6b8f4b39de7d1ae,
    0xfab91a6940fcb9cf,
    0x785c6ed015d3e316,
    0x181e920a7852b9d9,
];

#[used]
#[link_section = ".limine_requests"]
static mut BASE_REVISION: [u64; 3] = [0xf9562b2d5c95a6c8, 0x6a7b384944536bdc, 3];

#[repr(C)]
struct FramebufferRequest {
    id: [u64; 4],
    revision: u64,
    response: *const FramebufferResponse,
}

#[used]
#[link_section = ".limine_requests"]
static mut FRAMEBUFFER_REQUEST: FramebufferRequest = FramebufferRequest {
    id: [COMMON[0], COMMON[1], 0x9d5827dcd881dd75, 0xa3148604f6fab11b],
    revision: 0,
    response: null(),
};

#[repr(C)]
struct StackSizeRequest {
    id: [u64; 4],
    revision: u64,
    response: *const u8,
    stack_size: u64,
}

#[used]
#[link_section = ".limine_requests"]
static mut STACK_SIZE_REQUEST: StackSizeRequest = StackSizeRequest {
    id: [COMMON[0], COMMON[1], 0x224ef0460a8e8926, 0xe1cb0fc25f46ea3d],
    revision: 0,
    response: null(),
    stack_size: 256 * 1024,
};

#[repr(C)]
struct MemmapRequest {
    id: [u64; 4],
    revision: u64,
    response: *const MemmapResponse,
}

#[repr(C)]
struct MemmapResponse {
    revision: u64,
    count: u64,
    entries: *const *const MemmapEntry,
}

#[repr(C)]
struct MemmapEntry {
    base: u64,
    length: u64,
    kind: u64,
}

#[used]
#[link_section = ".limine_requests"]
static mut MEMMAP_REQUEST: MemmapRequest = MemmapRequest {
    id: [COMMON[0], COMMON[1], 0x67cf3d9d378a806f, 0xe304acdfc50c3c62],
    revision: 0,
    response: null(),
};

#[used]
#[link_section = ".limine_requests_end"]
static REQUESTS_END: [u64; 2] = [0xadc0e0531bb10d03, 0x9572709f31764c62];

#[repr(C)]
struct FramebufferResponse {
    revision: u64,
    count: u64,
    framebuffers: *const *const LimineFramebuffer,
}

#[repr(C)]
struct LimineFramebuffer {
    address: *mut u8,
    width: u64,
    height: u64,
    pitch: u64,
    bpp: u16,
    memory_model: u8,
    red_mask_size: u8,
    red_mask_shift: u8,
    green_mask_size: u8,
    green_mask_shift: u8,
    blue_mask_size: u8,
    blue_mask_shift: u8,
}

/// Der Bildschirmspeicher, in den wir zeichnen.
pub struct Framebuffer {
    pub addr: *mut u8,
    pub width: usize,
    pub height: usize,
    pub pitch: usize,
    pub bpp: u16,
    pub red_shift: u8,
    pub green_shift: u8,
    pub blue_shift: u8,
}

pub fn base_revision_supported() -> bool {
    // Limine setzt den letzten Wert auf 0, wenn die Revision unterstuetzt wird.
    unsafe { addr_of!(BASE_REVISION[2]).read_volatile() == 0 }
}

pub fn framebuffer() -> Option<Framebuffer> {
    unsafe {
        let _ = addr_of!(STACK_SIZE_REQUEST).read_volatile();
        let resp = addr_of!(FRAMEBUFFER_REQUEST.response).read_volatile();
        if resp.is_null() || (*resp).count == 0 {
            return None;
        }
        let fb = &**(*resp).framebuffers;
        if fb.bpp != 32 {
            return None;
        }
        Some(Framebuffer {
            addr: fb.address,
            width: fb.width as usize,
            height: fb.height as usize,
            pitch: fb.pitch as usize,
            bpp: fb.bpp,
            red_shift: fb.red_mask_shift,
            green_shift: fb.green_mask_shift,
            blue_shift: fb.blue_mask_shift,
        })
    }
}

/// Summe des Arbeitsspeichers, den NovaOS nutzen kann (frei, vom Bootloader
/// belegt, ACPI-Tabellen, Kernel selbst) - in Bytes.
pub fn usable_memory() -> u64 {
    unsafe {
        let resp = addr_of!(MEMMAP_REQUEST.response).read_volatile();
        if resp.is_null() {
            return 0;
        }
        let mut total = 0;
        for i in 0..(*resp).count as usize {
            let e = &**(*resp).entries.add(i);
            // 0 = frei, 2 = ACPI (freigebbar), 5 = Bootloader (freigebbar), 6 = Kernel
            if matches!(e.kind, 0 | 2 | 5 | 6) {
                total += e.length;
            }
        }
        total
    }
}
