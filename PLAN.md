# Zenit project plan

## Status and vision

**Planning only. Implemented product features: none.** There is no hardware
inventory, recommendation service, driver manager or firmware UI here. No
product license has been selected.

Zenit is the PinkStarOS layer for understanding hardware and integrating
trusted Debian drivers and firmware. It should make compatibility and risk
visible while keeping device inventory local and user control explicit. It
does not write or distribute new kernel drivers.

## Feature status

**Planned**

- Display CPU, GPU, memory, disks, PCI/USB, WLAN/Bluetooth, audio, display,
  touchpad and sensors; identify unknown devices as unknown.
- Use established sources such as udev/sysfs, lspci/lsusb, UPower, APT,
  fwupd/LVFS and polkit. Exact APIs and package dependencies are not selected.
- Assess Intel/AMD Mesa and VA-API, Nouveau/proprietary NVIDIA, hybrid-GPU
  offload and kernel/DKMS compatibility without claiming untested support.
- Report available firmware/microcode and relevant peripheral support:
  WLAN/BT, printers/scanners, touch/stylus, fingerprint, Thunderbolt/bolt and
  iio-sensor-proxy.
- For each recommendation show source, package, license, supported hardware,
  dependencies, download size, risks, reboot need and whether it is actually
  available from a configured trusted source.
- Install through signed Debian/Eclipse APT and PinkPkg only, after explicit
  confirmation and narrow authorization.
- Explain Secure Boot, DKMS and MOK. Never switch Secure Boot off automatically
  or state that a driver is compatible without evidence.
- Preserve fallback paths: prior kernel, TTY, software rendering and
  Sanctuary recovery; do not promise rollback where none is tested.

**Optional, gated**

- fwupd/LVFS firmware updates; show AC/charge prerequisites, vendor guidance
  and restart requirements. Never flash unattended.
- Proprietary NVIDIA packages only after license, source, Secure Boot and
  package-quality review.
- Orbit Settings hardware page and exportable diagnostics; all identifiers
  must be redacted/opt-in before export.

**Already implemented**

- No Zenit behavior exists. Debian, fwupd and kernel facilities are external
  systems and are not Zenit features.

## Components and interfaces

| Component | Role | Boundary |
|---|---|---|
| Inventory reader | Collect local device and driver facts | Read-only, minimal identifiers, no network by default |
| Capability evaluator | Compare observed facts with documented package/device rules | Show evidence and uncertainty; never infer unsupported compatibility |
| Recommendation view | Explain package/source/license/risk/reboot | No installation without user confirmation |
| APT/PinkPkg adapter | Request an authorized package transaction | Signed Debian/Eclipse sources; no free-form root command |
| fwupd adapter (optional) | Query and request supported firmware updates | Explicit per-update confirmation and battery/vendor checks |
| Orbit Settings integration (optional) | Display inventory and status | Narrow versioned status/action interface; no hardware logic in compositor |

No daemon, D-Bus schema, rules database format or GUI toolkit is selected.
Device IDs may be sensitive and must not be sent to a service as a default
behavior.

## Prerequisites and dependencies

- Debian 13 Trixie/amd64 baseline and supported kernel/firmware package matrix.
- Signed Debian/Eclipse sources, tested PinkPkg/Apt transaction contract and
  polkit boundaries before offering installation.
- Tested device fixtures and real hardware explicitly approved for validation.
- fwupd/LVFS is an optional existing mechanism; availability varies by device
  and firmware provider.
- Rust CLI and Orbit Kit are candidates only. Orbit Kit exists as a
  `publish = false` source-workspace crate; API/license review remains open.
- Review firmware and driver redistribution terms; do not set a project
  license or imply proprietary firmware rights.

## Security and privacy

- Inventory is local by default. Do not upload serial numbers, MAC addresses,
  hardware IDs or installed package lists without explicit opt-in and
  redaction preview.
- The default operation is inspect/report. Installation and firmware flashing
  are separate, named, authorized actions.
- No generic root command, arbitrary package source, unsigned artifact,
  automatic Secure Boot disablement or unattended flash.
- Validate the device and firmware applicability immediately before action;
  reject unsupported device, missing power conditions or stale state.
- Keep logs free of credentials and unnecessary stable identifiers.
- Do not restart network or graphics services on a developer machine without
  explicit permission.

## Failure handling

Handle unknown hardware, no network, missing firmware, unavailable source,
bad signature, dependency conflict, unsupported architecture/kernel, DKMS
build failure, Secure Boot rejection, MOK enrollment failure, inadequate
battery/AC, device disconnect, firmware update interruption, denied
authorization, unavailable sensor, stale inventory and missing recovery
kernel. Distinguish detection from verified support and show safe next steps;
never report an update as complete before the provider confirms it.

## Accessibility

Provide readable device names, plain-language risk and status, text/icons in
addition to color, keyboard navigation, DE/EN, screen-reader semantics, high
contrast and scalable/small-window layout. User can copy diagnostic text
without exposing identifiers by default. CLI output works without color and
without GUI.

## Inspiration and references

- [fwupd](https://fwupd.org/) and [LVFS documentation](https://lvfs.readthedocs.io/en/latest/) — firmware update mechanisms and provider requirements.
- [Debian firmware wiki](https://wiki.debian.org/Firmware) — Debian firmware context.
- [Orbit](https://github.com/MadeByMoritz/orbit) / [Orbit Kit](https://github.com/MadeByMoritz/orbit/tree/main/crates/orbit-kit) — read-only optional UI integration reference.
- [Styleguide-for-all](https://github.com/MadeByMoritz/Styleguide-for-all) — read-only and private.

## Delivery phases

1. **Inventory specification:** data minimization, supported fields, evidence
   levels and test fixtures.
2. **Read-only inventory:** local reporting with unknown/unsupported states
   and no privileged write path.
3. **Recommendations:** source/license/compatibility evidence and UI review;
   no automatic install.
4. **Authorized package actions:** signed APT/PinkPkg transaction, denied and
   failed states, recovery validation.
5. **Optional firmware/UI:** fwupd, accessibility, real hardware matrix and
   package lifecycle tests, each explicitly gated.

No phase beyond documentation has started.

## Open decisions

- Inventory schema and retention/reset policy.
- Supported hardware/test matrix and evidence threshold for recommendations.
- Package-source ownership and whether/how proprietary NVIDIA is in scope.
- fwupd actions exposed to Zenit versus delegated to existing tools.
- Secure Boot/MOK explanation and enrollment UX.
- UI/CLI boundary and Orbit integration API.
- Diagnostic export format and identifier redaction policy.

## Acceptance criteria

- [ ] Fixture tests distinguish detected, supported, unsupported and unknown hardware; no support claim is emitted without an evidence source.
- [ ] Inventory runs offline and does not transmit hardware identifiers.
- [ ] Recommendation records source, package, architecture, license status, risk, prerequisites, size and reboot requirement.
- [ ] Invalid signature, untrusted source, denied permission, package conflict and unsupported device prevent installation.
- [ ] Firmware update requires per-update confirmation and enforces documented power/vendor prerequisites; interruption is reported honestly.
- [ ] Secure Boot remains enabled unless a separately approved user action changes it; compatibility tests cover Secure Boot and MOK failure.
- [ ] TTY/software-rendering/prior-kernel/Sanctuary recovery routes are documented and testable.
- [ ] DE/EN, keyboard-only, screen reader, high contrast, scaling, no-color CLI and redacted export pass review.
- [ ] Debian package install/upgrade/remove/purge and licenses are reviewed before release.
