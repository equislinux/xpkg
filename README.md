<h1 align="center">xpkg</h1>

<p align="center">
  <strong>Package builder for the X</strong><br>
  Build, lint, sign, and publish <code>.xp</code> packages — the developer companion to
  <a href="https://github.com/equislinux/xpm">xpm</a>.
</p>

<p align="center">
    <img alt="License" src="https://img.shields.io/badge/license-GPL--3.0--or--later-blue.svg">
    <img alt="Rust" src="https://img.shields.io/badge/Rust-000000?logo=rust&logoColor=fff">
    <img alt="Platform" src="https://img.shields.io/badge/Platform-Linux-FCC624?logo=linux&logoColor=000">
    <img alt="Version" src="https://img.shields.io/badge/version-0.1.0-blue">
    <img alt="Tests" src="https://img.shields.io/badge/tests-local%20suite-2ea44f">
</p>

---

`xpkg` reads build recipes (**XBUILD** or **PKGBUILD** files), fetches sources,
compiles software in an isolated environment, and produces `.xp` packages ready
for installation with `xpm`.

## Documentation

Start with the [documentation index](docs/README.md). The short path is the
[Installation Guide](docs/INSTALLATION.md), then the
[Packaging Guide](docs/PACKAGING-GUIDE.md).

| Document | Contents |
|---|---|
| [Installation Guide](docs/INSTALLATION.md) | Build from source, requirements, install and setup. |
| [Packaging Guide](docs/PACKAGING-GUIDE.md) | Step-by-step tutorial to create your first package. |
| [CLI Reference](docs/CLI.md) | Complete command and flag reference. |
| [XBUILD Specification](docs/XBUILD.md) | The TOML recipe format in detail. |
| [Source Management](docs/SOURCES.md) | Download, verify, extract and cache sources. |
| [Package Signing](docs/SIGNING.md) | Key generation, signing and verification. |
| [Repository Management](docs/REPOSITORY.md) | Create and host package repositories. |
| [Linting Rules](docs/LINTING.md) | All lint checks and their severity levels. |
| [Kavrion Packaging](docs/kavrion.md) | Kernel and module layouts, metadata schema and examples. |
| [Generations](docs/GENERATIONS.md) | Version retention, provenance and generation alignment. |
| [Benchmarks](docs/BENCHMARKS.md) | xpkg vs makepkg methodology and recorded results. |
| [Real Example](docs/realexample.md) | End-to-end xfetch packaging run. |
| [Overview and status](docs/en/01-overview-and-status.md) / [Resumen y estado](docs/es/01-overview-and-status.md) | What xpkg is, capabilities and current status. |
| [Usage](docs/en/02-usage.md) / [Uso](docs/es/02-usage.md) | Installation, commands and workflows. |
| [Architecture](docs/en/03-architecture.md) / [Arquitectura](docs/es/03-architecture.md) | Repository tree, modules, pipeline and formats. |
| [Future integration](docs/en/04-future-integration.md) / [Integración futura](docs/es/04-future-integration.md) | End-to-end paths and open items. |

Project documents: [Roadmap](ROADMAP.md), [Changelog](CHANGELOG.md),
[Contributing](CONTRIBUTING.md), [Security policy](SECURITY.md),
[Support](SUPPORT.md), [Code of conduct](CODE_OF_CONDUCT.md),
[Wiki](https://github.com/equislinux/wiki).

## Status

Current version: `0.1.0`. Development status and milestones: [ROADMAP.md](ROADMAP.md).

## Testing

Run the workspace suite offline with `scripts/repo-cargo.sh xpkg test --offline`
from the kernel workspace. The `xpkg`↔`xpm` lifecycle tests skip themselves when
no `xpm` binary is available (`XPM_BIN` or a sibling checkout). The resolver E2E
asserts dependency order through `xpm install --print` because `xpm install`
prints the plan summary but not per-package download lines, and then verifies
the installed files and local database.

## License

GPL-3.0-or-later — see [LICENSE](LICENSE).
