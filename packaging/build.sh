#!/bin/sh
# SPDX-License-Identifier: LicenseRef-MOL-1.0
set -eu
cd "$(dirname "$0")/.."
cargo build --offline --locked --release
bin=target/release/zenit
version=$("$bin" --version | cut -d' ' -f2)
arch=$(dpkg --print-architecture)
out=${1:-target/packages}
mkdir -p "$out"
root=$(mktemp -d)
trap 'rm -rf "$root"' EXIT
chmod 755 "$root"
install -Dm755 "$bin" "$root/usr/bin/zenit"
install -Dm644 packaging/zenit-touchpad.service "$root/usr/lib/systemd/system/zenit-touchpad.service"
install -Dm644 packaging/80-zenit-touchpad.rules "$root/usr/lib/udev/rules.d/80-zenit-touchpad.rules"
install -Dm644 README.md "$root/usr/share/doc/zenit/README.md"
install -Dm644 LICENSE "$root/usr/share/doc/zenit/copyright"
install -Dm644 THIRD-PARTY-LICENSES "$root/usr/share/doc/zenit/THIRD-PARTY-LICENSES"
gzip -9n "$root/usr/share/doc/zenit/THIRD-PARTY-LICENSES"
mkdir -p "$root/usr/share/doc/zenit"
printf 'zenit (%s) stable; urgency=medium\n\n  * Release %s, see https://github.com/MadeByMoritz/Zenit/releases\n\n -- MadeByMoritz <MadeByMoritz@users.noreply.github.com>  %s\n' \
    "$version" "$version" "$(date -R -u -d "@${SOURCE_DATE_EPOCH:-$(date +%s)}")" |
    gzip -9n > "$root/usr/share/doc/zenit/changelog.gz"
install -Dm644 packaging/zenit-auto.service packaging/zenit-auto.timer -t "$root/usr/lib/systemd/system"
install -Dm755 packaging/postinst packaging/prerm packaging/postrm -t "$root/DEBIAN"
cat > "$root/DEBIAN/control" <<CONTROL
Package: zenit
Version: $version
Architecture: $arch
Maintainer: MadeByMoritz <MadeByMoritz@users.noreply.github.com>
Section: utils
Priority: optional
Depends: libc6 (>= 2.41), libgcc-s1, kmod, libinput10, apt, fwupd (>= 2.0), systemd, udev
Suggests: orbit-touchpad, orbit-settings, pkexec
Description: Linux driver and firmware package management with hardware diagnostics
 Zenit looks at the hardware of a computer, binds drivers that Linux
 leaves unbound, plans driver and firmware packages with a preview and
 a way back, and leads through BIOS updates with fwupd.
CONTROL
file=zenit_${version}_${arch}.deb
dpkg-deb --root-owner-group --build "$root" "$out/$file"
cd "$out"
sha256sum "$file" > SHA256SUMS
