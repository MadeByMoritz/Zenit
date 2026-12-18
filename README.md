# Zenit

Zenit is the planned PinkStarOS hardware, driver and firmware integration
project. It will describe and manage existing Debian mechanisms; it will not
develop its own device drivers.

**Status: planning only.** No hardware inventory, recommendation engine,
installer, firmware updater or GUI is implemented. No product license has been
selected.

- [Project plan, trust boundaries and acceptance criteria](PLAN.md)
- [Repository-specific working instructions](AGENTS.md)
- [Orbit desktop](https://github.com/MadeByMoritz/orbit) — read-only optional UI reference
- [Orbit Kit source](https://github.com/MadeByMoritz/orbit/tree/main/crates/orbit-kit) — read-only; integration is undecided
- [Styleguide-for-all](https://github.com/MadeByMoritz/Styleguide-for-all) — read-only; currently private

Hardware and serial-number data should remain local. Driver installation and
firmware flashing require explicit consent and a visible recovery path.
