# Zenit 1.3.0

Hardwarediagnose und Treiberverwaltung für Linux. Die CLI funktioniert ohne Orbit. Die [Produktspezifikation](docs/specification.md) beschreibt auch zukünftige Funktionen.

## Debian 13 auf amd64

Lade das Paket und SHA256SUMS aus demselben Release herunter. Prüfe die Prüfsumme vor der Installation.

```sh
sha256sum -c SHA256SUMS
sudo apt install ./zenit_1.3.0_amd64.deb
zenit touchpad --json
zenit diagnose
```

APT installiert libinput und kmod bei Bedarf. Bei der Paketkonfiguration und beim Hinzufügen des passenden HID-Geräts prüft Zenit Modell und Hardware. Nur bei einem ungebundenen Synaptics-Touchpad 0018:06CB:CDEA im Panasonic CFSV9 oder CF-SV9 lädt es das Kernelmodul hid_rmi. Bereits gebundene Geräte bleiben unverändert. Das Modul muss zum installierten Kernel gehören. Bei fehlendem Modul das passende Debian-Kernelpaket prüfen. Eine erneute Prüfung mit Aktivierung ist über `sudo zenit touchpad --apply` möglich. Fehler beim Laden werden gemeldet. `active` bestätigt die Treiberbindung. Die Gesten verarbeitet der Desktop, unter Orbit mit orbit-touchpad.

`zenit inventory`, `zenit firmware`, `zenit packages`, `zenit diagnose` und `zenit touchpad` lesen lokal und unterstützen `--json`. Hardware-IDs für die Inventur erfordern `--include-hardware-ids`. Berichte vor dem Teilen prüfen. Diese Diagnosebefehle übertragen keine Daten und installieren keine Pakete.

Mit `sudo apt remove zenit` entfällt die automatische Aktivierung durch Zenit. Laufende Treiber bleiben geladen.

## Entwicklung

Mit Rust und dpkg unter Debian bauen. Für Offline-Builds die Abhängigkeiten vorab mit `cargo fetch --locked` laden.

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
sh packaging/build.sh
```

## Treiberverwaltung in 1.1

In einer Orbit-Version mit Zenit-Seite öffnet `orbit-settings zenit` die Treiberverwaltung. Die Oberfläche nutzt Orbit Kit. Sie zeigt den Prüfbericht ohne erhöhte Rechte an. Änderungen am System werden über Polkit bestätigt. Die persönliche SV9-Empfehlung ändert ausschließlich die Eingabeeinstellungen des angemeldeten Benutzers.

| Befehl | Wirkung |
|---|---|
| `zenit manage plan` | Lokaler JSON-Bericht mit aktiven Modulen, fehlenden und installierten Paketen sowie letztem Installationssatz |
| `sudo zenit manage apply` | Hardware erneut prüfen, fehlende Pakete installieren und eindeutige unterstützte Module für ungebundene Geräte laden |
| `sudo zenit manage enable` | Systemweite Automatik aktivieren. Erste Prüfung nach rund zwei Minuten, danach alle sechs Stunden |
| `sudo zenit manage disable` | Weitere automatische Installationen stoppen |
| `sudo zenit manage profile-off` | Die spezielle SV9-Treiberaktivierung aussetzen. Mit `profile-on` wieder einschalten |
| `sudo zenit manage rollback` | Automatik stoppen und die zuletzt von Zenit hinzugefügten Pakete bei unverändertem Versionsstand entfernen |

Die Automatik ist anfangs ausgeschaltet. Sie verwendet die bereits eingerichteten APT-Quellen und die lokalen Paketlisten. Für viele Funk- und Grafikgeräte ist die Debian-Komponente non-free-firmware erforderlich. Zenit verändert keine Paketquellen. Bei fehlenden Kandidaten die Paketquellen prüfen und die Listen aktualisieren. Das Protokoll ist unter `journalctl -u zenit-auto.service` zu finden.

Die Zuordnung in [manage.rs](src/manage.rs) umfasst ausgewählte Intel-, AMD-, Realtek-, Broadcom-, Qualcomm- und MediaTek-Module, Intel-SOF und Mesa. Zenit identifiziert Geräte über gebundene Treiber oder eindeutige Modul-Aliasse. Andere Geräte können im Bericht erscheinen, ohne dass ein Paket empfohlen wird. Ein vorhandenes Paket garantiert keine funktionierende Hardware.

Vor einer Paketänderung prüft Zenit eine APT-Simulation. Zusätzliche Paketänderungen einschließlich neuer Abhängigkeiten erfordern eine manuelle Prüfung. Die Paketautomatik ersetzt keine geladenen Treiber und flasht kein BIOS oder Geräte-ROM. Firmwaredateien aus Paketen werden gegebenenfalls erst beim nächsten Start geladen. Vor der Rücknahme wichtige Daten sichern und den Zugang zu einem alternativen Netzwerk prüfen. Eine Rücknahme entfernt weder frühere Pakete noch laufende Module. Der letzte Installationssatz liegt in /var/lib/zenit/last.json.

## Laptop-Profile und Systemfirmware in 1.2

Die Erkennung nutzt PCI, USB, HID, ACPI, WMI, I²C, SDIO und Plattformgeräte. Modellübergreifende Regeln berücksichtigen unter anderem ThinkPad, IdeaPad, Dell, HP, ASUS, Acer, Panasonic und Surface. Die Marke allein löst keine Installation aus. Auf erkannten Laptops mit Intel- oder AMD-CPU prüft Zenit zusätzlich das Microcode-Paket. Bei erkennbaren virtuellen CPUs entfällt dieser Vorschlag. Die Paketzuordnung deckt nur unterstützte Komponenten ab.

| Aufruf | Wirkung |
|---|---|
| `zenit bios status` | Lokaler JSON-Bericht mit Version, Angebotsstatus und Stromprüfung ohne Geräte-ID |
| `zenit bios refresh` | Metadaten der in fwupd eingerichteten Quellen abrufen |
| `zenit bios wizard` | Interaktiver Ablauf mit optionaler Aktualisierung der Metadaten |
| `zenit bios update` | Interaktives Update eines eindeutig erkannten System-BIOS über fwupd |

Der Assistent setzt ein von fwupd als intern, unterstützt und aktualisierbar gemeldetes Systemgerät mit bekanntem Namen und Plugin voraus. Er zeigt die vom lokalen Katalog angebotene Version. Bei fehlenden Angeboten sind die Firmwarequellen, der Stand der Metadaten und die Unterstützung durch den Hersteller zu prüfen. Zenit verwendet keine fremden BIOS-Dateien. Die Freigaben und Hinweise von fwupd bleiben aktiv.

Vor dem Update Arbeit sichern, Wiederherstellungsschlüssel für verschlüsselte Laufwerke bereithalten und Netzteil anschließen. Zenit verlangt mindestens 50 Prozent Ladung bei jedem erkannten Systemakku. Bei mehreren möglichen Zielgeräten, geänderter Version, fehlender Stromversorgung oder fehlender Bestätigung wird kein Update gestartet. Den Vorgang nicht unterbrechen. Einen eventuell notwendigen Neustart selbst ausführen. Die Treiberautomatik und die Paketwiederherstellung betreffen ausschließlich Betriebssystempakete und Kernelmodule. Eine Rücknahme von BIOS-Updates ist darüber ausgeschlossen.

Weitere Informationen in der [fwupdmgr-Dokumentation](https://manpages.debian.org/trixie/fwupd/fwupdmgr.1.en.html).

## Prüfverlauf und Paketvorschau in 1.3

Der automatische Dienst speichert die letzten 20 abgeschlossenen Prüfläufe unter `/var/lib/zenit/checks.json`. Jeder Eintrag enthält den Zeitpunkt, eine Ergebniskategorie und die Anzahl installierter Pakete, geladener Module und fehlender Paketquellen. Gerätekennungen, Paketnamen und Ausgaben von Unterprozessen werden dort nicht abgelegt. Manuelle Scans ändern den Verlauf nicht. Der Verlauf beginnt mit der ersten automatischen Prüfung nach dem Update. Beim vollständigen Entfernen mit purge wird er gelöscht.

`zenit manage plan` liefert zusätzlich die Felder `checks`, `preview` und `undo`. Bei geplanten Änderungen führt Zenit eine APT-Simulation aus. Die Vorschau zeigt die Zielversionen und die Zahl zusätzlicher Paketänderungen. Eine zusätzliche Änderung oder ein Versionskonflikt blockiert die entsprechende Aktion. Vor der Rücknahme prüft Zenit den Plan bereits vor dem Abschalten des Timers. Die Simulation ist eine Momentaufnahme. Zenit prüft den Paketplan vor der Ausführung erneut.

In Orbit öffnet `orbit-settings zenit.history` den Prüfverlauf. Die Schaltfläche „Diagnose kopieren“ kopiert ausschließlich Zähler und den Automatikstatus. Der vollständige CLI-Bericht enthält mehr Informationen und sollte vor der Weitergabe geprüft werden.
