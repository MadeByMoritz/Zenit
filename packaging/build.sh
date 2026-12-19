#!/bin/sh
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
install -Dm644 README.MD "$root/usr/share/doc/zenit/README.md"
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
CONTROL
file=zenit_${version}_${arch}.deb
dpkg-deb --root-owner-group --build "$root" "$out/$file"
cd "$out"
sha256sum "$file" > SHA256SUMS
