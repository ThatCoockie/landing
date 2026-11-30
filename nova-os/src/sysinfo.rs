//! Hardware-Erkennung: Prozessor (CPUID), Arbeitsspeicher (vom Bootloader)
//! und alle PCI-Geraete. Daraus ergibt sich, welche Treiber NovaOS braucht.
//!
//! Alles wird einmal beim Start ermittelt und danach nur noch angezeigt.

use crate::arch::{inl, outl};
use core::arch::x86_64::__cpuid;

pub const MAX_DEVICES: usize = 48;

#[derive(Clone, Copy, Default)]
pub struct PciDevice {
    pub bus: u8,
    pub slot: u8,
    pub func: u8,
    pub vendor: u16,
    pub device: u16,
    pub class: u8,
    pub subclass: u8,
    pub prog_if: u8,
}

pub struct Info {
    pub cpu_name: [u8; 48],
    pub cpu_name_len: usize,
    pub threads: u32,
    pub aes_ni: bool,
    pub rdrand: bool,
    pub nx: bool,
    pub smep: bool,
    pub smap: bool,
    pub vmx: bool,
    pub memory_bytes: u64,
    pub devices: [PciDevice; MAX_DEVICES],
    pub device_count: usize,
}

impl Info {
    pub fn cpu_name(&self) -> &str {
        core::str::from_utf8(&self.cpu_name[..self.cpu_name_len]).unwrap_or("Unbekannter Prozessor")
    }

    pub fn devices(&self) -> &[PciDevice] {
        &self.devices[..self.device_count]
    }
}

pub fn detect() -> Info {
    let mut info = Info {
        cpu_name: [0; 48],
        cpu_name_len: 0,
        threads: 1,
        aes_ni: false,
        rdrand: false,
        nx: false,
        smep: false,
        smap: false,
        vmx: false,
        memory_bytes: crate::boot::usable_memory(),
        devices: [PciDevice::default(); MAX_DEVICES],
        device_count: 0,
    };
    detect_cpu(&mut info);
    scan_pci(&mut info);
    info
}

#[allow(unused_unsafe)] // __cpuid ist je nach Rust-Version (un)sicher markiert
fn detect_cpu(info: &mut Info) {
    unsafe {
        let max_basic = __cpuid(0).eax;
        let max_ext = __cpuid(0x8000_0000).eax;

        if max_ext >= 0x8000_0004 {
            let mut pos = 0;
            for leaf in 0x8000_0002u32..=0x8000_0004 {
                let r = __cpuid(leaf);
                for reg in [r.eax, r.ebx, r.ecx, r.edx] {
                    for b in reg.to_le_bytes() {
                        info.cpu_name[pos] = b;
                        pos += 1;
                    }
                }
            }
            // Nullbytes und Leerzeichen am Rand entfernen, Mehrfach-Leerzeichen kuerzen.
            let raw = info.cpu_name;
            let mut out = 0;
            let mut last_space = true;
            for &b in raw.iter().take_while(|&&b| b != 0) {
                let space = b == b' ';
                if space && last_space {
                    continue;
                }
                info.cpu_name[out] = b;
                out += 1;
                last_space = space;
            }
            while out > 0 && info.cpu_name[out - 1] == b' ' {
                out -= 1;
            }
            info.cpu_name_len = out;
        }

        if max_basic >= 1 {
            let r = __cpuid(1);
            info.threads = ((r.ebx >> 16) & 0xFF).max(1);
            info.aes_ni = r.ecx & (1 << 25) != 0;
            info.rdrand = r.ecx & (1 << 30) != 0;
            info.vmx = r.ecx & (1 << 5) != 0;
        }
        if max_basic >= 7 {
            let r = __cpuid(7);
            info.smep = r.ebx & (1 << 7) != 0;
            info.smap = r.ebx & (1 << 20) != 0;
        }
        if max_ext >= 0x8000_0001 {
            info.nx = __cpuid(0x8000_0001).edx & (1 << 20) != 0;
        }
    }
}

fn pci_read(bus: u8, slot: u8, func: u8, offset: u8) -> u32 {
    let addr = 0x8000_0000u32
        | (bus as u32) << 16
        | (slot as u32) << 11
        | (func as u32) << 8
        | (offset as u32 & 0xFC);
    outl(0xCF8, addr);
    inl(0xCFC)
}

fn scan_pci(info: &mut Info) {
    for bus in 0..=255u8 {
        for slot in 0..32u8 {
            if pci_read(bus, slot, 0, 0) & 0xFFFF == 0xFFFF {
                continue;
            }
            let multi = (pci_read(bus, slot, 0, 0x0C) >> 16) & 0x80 != 0;
            for func in 0..if multi { 8 } else { 1 } {
                let id = pci_read(bus, slot, func, 0);
                if id & 0xFFFF == 0xFFFF || info.device_count == MAX_DEVICES {
                    continue;
                }
                let class = pci_read(bus, slot, func, 0x08);
                info.devices[info.device_count] = PciDevice {
                    bus,
                    slot,
                    func,
                    vendor: id as u16,
                    device: (id >> 16) as u16,
                    class: (class >> 24) as u8,
                    subclass: (class >> 16) as u8,
                    prog_if: (class >> 8) as u8,
                };
                info.device_count += 1;
            }
        }
    }
}

pub fn vendor_name(id: u16) -> &'static str {
    match id {
        0x8086 | 0x8087 => "Intel",
        0x10EC => "Realtek",
        0x168C => "Qualcomm Atheros",
        0x1969 => "Atheros",
        0x14E4 => "Broadcom",
        0x10DE => "NVIDIA",
        0x1002 | 0x1022 => "AMD",
        0x1B21 => "ASMedia",
        0x1217 => "O2 Micro",
        0x1180 => "Ricoh",
        0x1814 => "Ralink",
        0x11AB => "Marvell",
        0x144D => "Samsung",
        0x15B7 => "SanDisk",
        0x1C5C => "SK hynix",
        0x1234 => "QEMU",
        0x1AF4 | 0x1B36 => "QEMU/Virtio",
        _ => "Unbekannt",
    }
}

/// Bedeutung fuer NovaOS: Name des Geraetetyps, ob es wichtig ist, und in
/// welchem Meilenstein der Treiber kommt (0 = laeuft bereits).
pub struct Kind {
    pub name: &'static str,
    pub important: bool,
    pub milestone: u8,
}

pub fn kind(d: &PciDevice) -> Kind {
    let k = |name, important, milestone| Kind { name, important, milestone };
    match (d.class, d.subclass, d.prog_if) {
        (0x01, 0x06, _) => k("SATA-Festplatte/SSD (AHCI)", true, 3),
        (0x01, 0x08, _) => k("NVMe-SSD", true, 3),
        (0x01, 0x01, _) => k("IDE-Festplatte", true, 3),
        (0x01, _, _) => k("Speicher-Controller", true, 3),
        (0x02, 0x00, _) => k("Netzwerkkabel (Ethernet)", true, 6),
        (0x02, 0x80, _) => k("WLAN / Netzwerk", true, 6),
        (0x02, _, _) => k("Netzwerk", true, 6),
        (0x0D, _, _) => k("Funk (WLAN/Bluetooth)", true, 6),
        (0x03, _, _) => k("Grafik (Basisbetrieb läuft)", true, 0),
        (0x04, 0x03, _) => k("Sound (HD Audio)", true, 7),
        (0x04, _, _) => k("Multimedia", true, 7),
        (0x0C, 0x03, 0x30) => k("USB 3.0 (xHCI)", true, 4),
        (0x0C, 0x03, 0x20) => k("USB 2.0 (EHCI)", true, 4),
        (0x0C, 0x03, _) => k("USB 1.1", true, 4),
        (0x0C, 0x05, _) => k("SMBus (Sensoren)", false, 7),
        (0x07, 0x80, _) => k("Intel Management Engine", false, 0),
        (0x07, _, _) => k("Kommunikation", false, 7),
        (0x08, _, _) => k("Systembaustein", false, 0),
        (0x06, 0x00, _) => k("Host-Brücke (Chipsatz)", false, 0),
        (0x06, 0x01, _) => k("LPC-Brücke (Tastatur, Uhr)", false, 0),
        (0x06, _, _) => k("PCI-Brücke", false, 0),
        (0x11, _, _) => k("Temperatursensor", false, 7),
        (0xFF, _, _) => k("Unbekannt", false, 0),
        _ => k("Sonstiges Gerät", false, 0),
    }
}
