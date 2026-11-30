//! NovaOS - Kernel
//!
//! Grundprinzipien:
//!  * Sicherheit: Rust (speichersicher), keine Fremdbibliotheken, keine Netzwerkdienste.
//!  * Sparsamkeit: keine Hintergrundprozesse, die CPU schlaeft bis ein Ereignis eintrifft.
//!  * Fluessig: es wird nur neu gezeichnet, was sich tatsaechlich geaendert hat.

#![no_std]
#![no_main]

mod arch;
mod boot;
mod desktop;
mod font;
mod font_data;
mod gfx;
mod input;
mod rtc;
mod serial;
mod sysinfo;
mod util;
mod wallpaper;

use core::panic::PanicInfo;

#[no_mangle]
extern "C" fn kmain() -> ! {
    serial::init();
    kprintln!("NovaOS 0.1 startet ...");

    if !boot::base_revision_supported() {
        kprintln!("Bootloader zu alt: Limine-Basisrevision wird nicht unterstuetzt.");
        arch::halt_forever();
    }
    let Some(fb) = boot::framebuffer() else {
        kprintln!("Kein Bildschirm (Framebuffer) gefunden.");
        arch::halt_forever();
    };
    kprintln!("Bildschirm: {}x{} ({} bpp)", fb.width, fb.height, fb.bpp);

    arch::init();
    kprintln!("Interrupts eingerichtet.");
    input::init();
    kprintln!("Tastatur und Maus bereit.");
    rtc::init();

    let mut desktop = desktop::Desktop::new(fb);
    kprintln!("Oberflaeche gezeichnet. CPU geht in den Ruhemodus, bis etwas passiert.");
    arch::enable_interrupts();
    desktop.run()
}

#[panic_handler]
fn panic(info: &PanicInfo) -> ! {
    arch::disable_interrupts();
    kprintln!("KERNEL-PANIK: {}", info);
    arch::halt_forever()
}
