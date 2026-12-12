# Changelog

All notable changes to this project are documented in this file.

## Unreleased

### Added

- `xpkg kavrion kernel`: build a `kavrion-kernel` `.xp` from `kernel.efi`,
  `initramfs.cpio` and optional Kavrion metadata.
- `xpkg kavrion module`: build a `kavrion-module-<name>` `.xp` from a `.kmod`
  and schema 1 TOML metadata.
- `xpkg kavrion inspect`: validate Kavrion kernel/module layouts, relations and
  artifacts, with human-readable and `--json` output.
- `xpkg-core::kavrion`: modular builders, metadata schema, inspection types and
  unit tests.
- `docs/kavrion.md`: layouts, metadata schema, examples and limits.
- CLI reference, README and packaging documentation for the Kavrion commands.

### Fixed

- Applied the current `clippy::unnecessary_sort_by` suggestion in PKGBUILD
  variable expansion (no behavior change).
- `e2e_xpm_lifecycle`: `xpm_resolves_dependency_closure_end_to_end` no longer
  expects per-package download lines from `xpm install` (xpm only prints the
  plan summary). The test now checks dependency order with
  `xpm install --print` before installing and keeps the final install/DB
  assertions.
