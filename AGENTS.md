# Zenit repository instructions

## Scope and status

- `PLAN.md` is a proposal. No inventory, driver manager, recommendation
  database or firmware interface is implemented here.
- Do not create kernel drivers, a firmware flasher or a new license as part of
  preparation. Preserve user changes.

## Safety and privacy

- Keep inventory local and read-only by default. Treat serial numbers, MAC
  addresses and hardware IDs as sensitive; never upload or publish them
  without explicit user consent.
- Never infer compatibility from detection alone. Show evidence, uncertainty,
  source, license and recovery implications.
- Package installation must use trusted signed Debian/Eclipse sources and
  narrow authorization. Firmware flashing must be per-update and
  user-confirmed; never disable Secure Boot automatically.
- Do not restart services or test on real hardware without explicit
  authorization.

## Dependencies and references

- fwupd/LVFS, udev/sysfs, APT, PinkPkg, Rust and Orbit Kit are candidates or
  external facilities, not approved dependencies.
- [Orbit](https://github.com/MadeByMoritz/orbit),
  [Orbit Kit](https://github.com/MadeByMoritz/orbit/tree/main/crates/orbit-kit)
  and [Styleguide-for-all](https://github.com/MadeByMoritz/Styleguide-for-all)
  are read-only. Orbit Kit is an unpublished path crate requiring API/license
  review. The styleguide is private: no edit, push or PR without explicit prior
  permission.
- Keep the UI keyboard/screen-reader accessible and state uncertainty without
  color-only signals.
- Before review, validate docs/links, Markdown and `git diff --check`; do not
  add unverified package sources or licenses.
