# xpkg Documentation

`xpkg` reads XBUILD or PKGBUILD recipes, fetches sources, builds in an isolated
environment and produces `.xp` packages ready for installation with `xpm`.
This index lists the guides, the reference pages and the project documents.

## Start here

- [Installation Guide](INSTALLATION.md) — build from source, requirements and setup.
- [Packaging Guide](PACKAGING-GUIDE.md) — step-by-step tutorial to create your first package.
- [Real Example](realexample.md) — end-to-end `xfetch` packaging run with `xpkg` and `xpm`.

## Guides and reference

| Document | Contents |
|---|---|
| [Installation Guide](INSTALLATION.md) | Requirements, build from source, install, configuration and verification. |
| [Packaging Guide](PACKAGING-GUIDE.md) | Tutorial: recipe, build, inspect, lint, install and publish. |
| [CLI Reference](CLI.md) | Complete command and flag reference. |
| [XBUILD Specification](XBUILD.md) | The TOML recipe format, sections, fields and validation. |
| [Source Management](SOURCES.md) | Download, verify, extract and cache sources. |
| [Package Signing](SIGNING.md) | Key generation, signing and verification. |
| [Repository Management](REPOSITORY.md) | Create, sign and host package repositories. |
| [Linting Rules](LINTING.md) | All lint checks and their severity levels. |
| [Kavrion Packaging](kavrion.md) | Kernel and module layouts, metadata schema and examples. |
| [Generations](GENERATIONS.md) | Version retention, provenance and generation alignment. |
| [Benchmarks](BENCHMARKS.md) | xpkg vs makepkg methodology and recorded results. |

## Architecture and status

The four-part series is available in English and Spanish.

| English | Español | Contents |
|---|---|---|
| [Overview and status](en/01-overview-and-status.md) | [Resumen y estado](es/01-overview-and-status.md) | What xpkg is, its role, capabilities and current status. |
| [Usage](en/02-usage.md) | [Uso](es/02-usage.md) | Installation, commands, flags and workflows. |
| [Architecture](en/03-architecture.md) | [Arquitectura](es/03-architecture.md) | Repository tree, modules, build pipeline and formats. |
| [Future integration](en/04-future-integration.md) | [Integración futura](es/04-future-integration.md) | End-to-end paths, open items and stable agreements. |

## Project

- [Roadmap](../ROADMAP.md) — phases, status and versioning convention.
- [Changelog](../CHANGELOG.md) — release history.
- [Contributing](../CONTRIBUTING.md) — development workflow.
- [Security policy](../SECURITY.md) — vulnerability reporting.
- [Support](../SUPPORT.md) — where to get help.
- [Code of conduct](../CODE_OF_CONDUCT.md) — community rules.
- [License](../LICENSE) — GPL-3.0-or-later.
- [Wiki](https://github.com/equislinux/wiki) — project documentation.
