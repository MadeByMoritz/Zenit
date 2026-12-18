# Zenit 1.0.0

Lokale Hardwarediagnose für Linux und automatische Treiberaktivierung für das Panasonic CF-SV9. Die CLI funktioniert ohne Orbit. Die [Produktspezifikation](docs/specification.md) beschreibt auch zukünftige Funktionen.

## Debian 13 auf amd64

Lade das Paket und SHA256SUMS aus demselben Release herunter. Prüfe die Prüfsumme vor der Installation.

```sh
sha256sum -c SHA256SUMS
sudo apt install ./zenit_1.0.0_amd64.deb
zenit touchpad --json
zenit diagnose
```

APT installiert libinput und kmod bei Bedarf. Bei der Paketkonfiguration und beim Hinzufügen des passenden HID-Geräts prüft Zenit Modell und Hardware. Nur bei einem ungebundenen Synaptics-Touchpad 0018:06CB:CDEA im Panasonic CFSV9 oder CF-SV9 lädt es das Kernelmodul hid_rmi. Bereits gebundene Geräte bleiben unverändert. Das Modul muss zum installierten Kernel gehören. Bei fehlendem Modul das passende Debian-Kernelpaket prüfen. Eine erneute Prüfung mit Aktivierung ist über `sudo zenit touchpad --apply` möglich. Fehler beim Laden werden gemeldet. `active` bestätigt die Treiberbindung. Die Gesten verarbeitet der Desktop, unter Orbit mit orbit-touchpad.

`zenit inventory`, `zenit firmware`, `zenit packages`, `zenit diagnose` und `zenit touchpad` lesen lokal und unterstützen `--json`. Hardware-IDs für die Inventur erfordern `--include-hardware-ids`. Berichte vor dem Teilen prüfen. Es gibt keinen automatischen Upload und keine Firmware-Updates.

Mit `sudo apt remove zenit` entfällt die automatische Aktivierung durch Zenit. Laufende Treiber bleiben geladen.

## Entwicklung

Mit Rust und dpkg unter Debian bauen. Für Offline-Builds die Abhängigkeiten vorab mit `cargo fetch --locked` laden.

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
sh packaging/build.sh
```
