<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/dunkel.png">
    <img src="assets/hell.png" width="420" alt="PinkStar Operating System">
  </picture>
</p>

# Zenit

Zenit erkennt Hardware unter Linux und zeigt, welche Treiber und Firmwarepakete für das Gerät infrage kommen. Unter PinkStarOS findest du Zenit in **Orbit → Einstellungen → Treiber und Firmware**. Die Kommandozeile funktioniert auch ohne Orbit.

[Version 1.3.3 herunterladen](https://github.com/MadeByMoritz/Zenit/releases/tag/v1.3.3) · [PinkStarOS](https://github.com/MadeByMoritz/PinkStarOS) · [Orbit](https://github.com/MadeByMoritz/orbit)

## Installation auf Debian 13 für amd64

Lade das Debian-Paket und `SHA256SUMS` aus demselben Release in einen eigenen Ordner. Öffne dort ein Terminal und prüfe vor der Installation die Prüfsumme.

```sh
sha256sum -c SHA256SUMS && sudo apt install "$PWD/zenit_1.3.3_amd64.deb"
```

## Das eigene Gerät prüfen

| Befehl | Ergebnis |
| --- | --- |
| `zenit diagnose` | Überblick über die erkannte Hardware und mögliche Probleme |
| `zenit manage plan` | Paketvorschau, bisherige Prüfungen und mögliche Rücknahme als JSON |
| `zenit touchpad --json` | Treiberbindung und Status des Touchpads |
| `zenit bios status` | Informationen zur Systemfirmware, verfügbaren Updates und Stromversorgung |

Die Erkennung unterstützt unter anderem Geräte von Lenovo, Dell, HP, ASUS, Acer, Panasonic und Microsoft. Welche Pakete Zenit empfiehlt, hängt von den erkannten Komponenten und den eingerichteten Paketquellen ab. Beim Panasonic CF-SV9 kann Zenit für das passende ungebundene Synaptics-Touchpad das Kernelmodul `hid_rmi` laden.

## Automatik und Firmware

Mit `sudo zenit manage enable` aktivierst du die systemweite Paketautomatik. Sie prüft nach rund zwei Minuten und anschließend alle sechs Stunden. Zenit simuliert die Paketänderungen vorab. Zusätzliche Änderungen erfordern eine manuelle Prüfung. Mit `sudo zenit manage disable` stoppst du die Automatik. Die letzten 20 automatischen Prüfungen findest du unter `orbit-settings zenit.history`.

BIOS-Updates laufen separat über den interaktiven Assistenten `zenit bios wizard` und benötigen Unterstützung durch fwupd. Die Paketrücknahme kann kein BIOS-Update rückgängig machen.

## Entwicklung

```sh
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
sh packaging/build.sh
```

[Hardwarezuordnung](src/manage.rs) · [BIOS-Assistent](src/bios.rs) · [Prüfverlauf](src/manage/review.rs)

## Lizenz

[Moritz Open License 1.0](LICENSE). Die Lizenzen der eingebundenen Bibliotheken stehen in [THIRD-PARTY-LICENSES](THIRD-PARTY-LICENSES) und im Paket unter `/usr/share/doc/zenit/`.
