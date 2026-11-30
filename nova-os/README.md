# NovaOS

Ein eigenes Betriebssystem von Grund auf: schlank, sicher, ohne Konto, im Apple-Stil.
Ziel-Hardware: ältere Intel-Laptops (z. B. Core i5-4200U, 4 GB RAM).

![NovaOS Startbildschirm](docs/screenshot-start.png)

## Grundprinzipien

| Ziel | Umsetzung |
|---|---|
| **Sicher** | Kernel in Rust (verhindert ganze Klassen von Sicherheitslücken), keine Fremdbibliotheken, kein Netzwerkdienst, der von außen erreichbar ist |
| **Sparsam** | Keine Hintergrundprozesse. Kein Zeitgeber-„Herzschlag“: Die CPU schläft (`hlt`), bis Tastatur, Maus oder die Uhr sie weckt. Im Leerlauf ist das **1 Weckruf pro Sekunde**. |
| **Flüssig** | Nur geänderte Bildbereiche werden neu gezeichnet. Milchglas-Effekt und Hintergrund werden einmal beim Start berechnet. |
| **Ohne Konto** | Kein Benutzerkonto, keine Anmeldung, keine Telemetrie |
| **Klein** | Der Kernel ist rund 135 KB groß. |

## Stand: Meilenstein 1 ✅

- Startet per **BIOS und UEFI**, von CD/ISO oder USB-Stick (Bootloader: Limine)
- Grafische Oberfläche: Menüleiste mit Uhr, Dock mit Tooltips, Fenster mit Schatten und abgerundeten Ecken
- Fenster verschieben, in den Vordergrund holen, schließen
- Maus (PS/2 und Touchpad) und Tastatur mit **deutschem Layout** (Umlaute, ß, €, AltGr)
- App „Notizen“ zum Tippen
- Kantengeglättete Schrift (Inter)

![Bedienung](docs/screenshot-bedienung.png)

## Fahrplan

| # | Meilenstein | Inhalt |
|---|---|---|
| 1 | ✅ Kernel & Oberfläche | Start, Grafik, Maus, Tastatur, stromsparende Ereignisschleife |
| 2 | Speicher & Multitasking | Speicherverwaltung, Heap, Tickless-Timer, Prozesse, Terminal |
| 3 | Festplatte & Verschlüsselung | SSD-Treiber (AHCI), Dateisystem, **Vollverschlüsselung (AES-256-XTS, Schlüssel per Argon2id aus deinem Passwort)**, Passwortabfrage beim Start |
| 4 | USB | xHCI-Treiber: USB-Mäuse, Tastaturen, USB-Sticks |
| 5 | Programme | Eigene Apps als isolierte Prozesse (Sandbox), Systemaufrufe, Programm-Lader |
| 6 | Hardware | Akku-Anzeige, Helligkeit, Ruhezustand, Sound, WLAN |
| 7 | **Windows-Programme** | `.exe`-Lader (PE-Format) und Nachbau der Windows-Schnittstellen. Dafür lassen sich Teile des freien Projekts Wine übernehmen. |
| 8 | **Mac-Programme** | `.dmg` öffnen und lesen (HFS+/APFS) ist gut machbar. Mac-Programme *ausführen* erfordert einen Nachbau großer Teile von macOS. Das ist der mit Abstand schwierigste Punkt. |

## Bauen und Testen

Voraussetzungen (Ubuntu/Debian): `rustup target add x86_64-unknown-none`,
`apt install qemu-system-x86 xorriso ovmf`

```sh
make            # baut build/novaos.iso
make run        # startet NovaOS in einem virtuellen PC (BIOS)
make run-uefi   # dasselbe mit UEFI
python3 tools/qemu_test.py   # automatischer Test mit Bildschirmfotos in build/shots/
```

## Auf dem echten Laptop ausprobieren

1. `build/novaos.iso` mit **balenaEtcher** oder **Rufus** (DD-Modus) auf einen USB-Stick schreiben
2. Laptop neu starten und das Boot-Menü öffnen (je nach Hersteller F12, F9, F10 oder Esc)
3. USB-Stick wählen. Falls nötig, vorher **Secure Boot** im BIOS ausschalten.

NovaOS verändert nichts auf der Festplatte. Es läuft komplett vom Stick, und
nach dem Abziehen startet der Laptop wieder wie vorher.

## Aufbau des Codes

```
src/main.rs       Startpunkt des Kernels
src/boot.rs       Schnittstelle zum Bootloader (eigene Umsetzung)
src/arch.rs       Interrupts, Interrupt-Controller, Schlafmodus der CPU
src/input.rs      Tastatur (QWERTZ) und Maus
src/rtc.rs        Uhr
src/gfx.rs        Zeichenfunktionen (Kantenglättung, Schatten, Text)
src/wallpaper.rs  Hintergrundbild und Milchglas-Effekt
src/desktop.rs    Schreibtisch, Fenster, Dock, Menüleiste
tools/            Schrift-Generator und Testskript
```

Schrift: [Inter](https://rsms.me/inter/) (SIL Open Font License 1.1).
