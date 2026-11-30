# NovaOS bauen und testen
#   make          -> baut build/novaos.iso (startet per BIOS und UEFI, auch vom USB-Stick)
#   make run      -> startet NovaOS in QEMU (BIOS)
#   make run-uefi -> startet NovaOS in QEMU (UEFI)

LIMINE_VERSION := v11.4.1-binary
KERNEL := target/x86_64-unknown-none/release/nova-kernel
ISO := build/novaos.iso
QEMU_FLAGS := -M q35 -m 512M -cdrom $(ISO) -serial stdio -rtc base=localtime

.PHONY: all kernel run run-uefi clean

all: $(ISO)

kernel:
	cargo build --release

limine/limine:
	[ -d limine ] || git clone --depth 1 --branch $(LIMINE_VERSION) https://github.com/limine-bootloader/limine.git
	$(MAKE) -C limine

$(ISO): kernel limine/limine limine.conf
	rm -rf build/iso_root
	mkdir -p build/iso_root/boot/limine build/iso_root/EFI/BOOT
	cp $(KERNEL) build/iso_root/boot/nova-kernel
	cp limine.conf limine/limine-bios.sys limine/limine-bios-cd.bin limine/limine-uefi-cd.bin build/iso_root/boot/limine/
	cp limine/BOOTX64.EFI limine/BOOTIA32.EFI build/iso_root/EFI/BOOT/
	xorriso -as mkisofs -R -r -J -b boot/limine/limine-bios-cd.bin \
		-no-emul-boot -boot-load-size 4 -boot-info-table -hfsplus \
		-apm-block-size 2048 --efi-boot boot/limine/limine-uefi-cd.bin \
		-efi-boot-part --efi-boot-image --protective-msdos-label \
		build/iso_root -o $(ISO) 2>/dev/null
	./limine/limine bios-install $(ISO) 2>/dev/null
	@echo "Fertig: $(ISO)"

run: $(ISO)
	qemu-system-x86_64 $(QEMU_FLAGS)

run-uefi: $(ISO)
	qemu-system-x86_64 $(QEMU_FLAGS) -bios /usr/share/ovmf/OVMF.fd

clean:
	cargo clean
	rm -rf build
