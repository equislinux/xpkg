# xpkg CLI Reference

Complete reference for all xpkg commands, flags, and usage patterns.

---

## Global Flags

These flags can be used with any subcommand.

| Flag | Short | Value | Description |
|------|-------|-------|-------------|
| `--config` | `-c` | `PATH` | Path to configuration file (default: `~/.config/xpkg/xpkg.conf`) |
| `--verbose` | `-v` | — | Increase verbosity (`-v`, `-vv`, `-vvv`) |
| `--no-confirm` | — | — | Suppress confirmation prompts |
| `--no-color` | — | — | Disable colored output |

---

## Commands

### `build` — Build a Package

Build a `.xp` package from an XBUILD or PKGBUILD recipe. Runs the full
pipeline: parse recipe → fetch sources → prepare → build → check → package →
strip → archive → sign.

```bash
xpkg build [OPTIONS]
```

| Flag | Short | Value | Description |
|------|-------|-------|-------------|
| `--file` | `-f` | `PATH` | Path to the XBUILD or PKGBUILD file (default: `./XBUILD`) |
| `--pkgbuild` | — | — | Parse the recipe as a PKGBUILD instead of XBUILD |
| `--builddir` | `-d` | `PATH` | Alternative build directory (overrides config) |
| `--outdir` | `-o` | `PATH` | Output directory for the built `.xp` package (overrides config) |
| `--no-check` | — | — | Skip the `check()` phase |
| `--sign` | — | — | Sign the package after building (requires `sign_key` in config) |

**Examples:**

```bash
xpkg build                             # Build from ./XBUILD
xpkg build -f path/to/XBUILD          # Build from a specific file
xpkg build --pkgbuild -f ./PKGBUILD   # Build from a PKGBUILD
xpkg build --no-check -o ./out        # Skip tests, output to ./out
xpkg build --sign                      # Build and sign the package
xpkg build -d /tmp/mybuild -o ./pkgs  # Custom build and output dirs
```

**Build pipeline steps:**

1. Parse and validate the recipe
2. Lint the recipe sources (`source-unpinned` warnings are reported, never fatal)
3. Apply CLI overrides (builddir, outdir)
4. Fetch, checksum-verify and extract declared sources (cached under
   `source_cache`, default `~/.cache/xpkg/sources`); skipped when the recipe
   has no `[source]`
5. Run the build pipeline (prepare → build → check → package); phase bodies
   run wrapped in a shell function and see the makepkg variables
6. Strip ELF binaries (if `strip_binaries = true` in config)
7. Create `.xp` archive with extended `.BUILDINFO` provenance
   (`x:recipe_sha256`, `x:source_commit`, `x:tool_version`)
8. Sign the package (if `--sign` or `sign = true` in config)

---

### `lint` — Lint a Package Archive

Run quality checks on a built `.xp` package archive. Extracts the archive,
reads `.PKGINFO`, and runs all lint rules.

```bash
xpkg lint <PACKAGE> [OPTIONS]
```

| Argument | Description |
|----------|-------------|
| `PACKAGE` | Path to the `.xp` package archive to lint |

| Flag | Description |
|------|-------------|
| `--strict` | Treat lint warnings as errors (exit code 1) |

**Examples:**

```bash
xpkg lint hello-2.12-1-x86_64.xp          # Run lint checks
xpkg lint hello-2.12-1-x86_64.xp --strict # Fail on any warning
```

**Lint categories:**

- Permission checks — world-writable files, suid/sgid, ownership
- Path checks — files in non-standard locations (`/usr/local`, etc.)
- Metadata checks — `.PKGINFO` completeness and correctness
- Dependency checks — ELF dependencies vs declared depends
- ELF analysis — RPATH, TEXTREL, stack protector

Recipe-level source checks (`source-unpinned`) run at the start of
`xpkg build`, not on a built archive.

See [Linting Rules](LINTING.md) for the complete list.

---

### `info` — Display Package Metadata

Display metadata from a built `.xp` package archive without installing it.

```bash
xpkg info <PACKAGE> [OPTIONS]
```

| Argument | Description |
|----------|-------------|
| `PACKAGE` | Path to the `.xp` package archive |

| Flag | Short | Description |
|------|-------|-------------|
| `--files` | `-l` | List all files contained in the package |
| `--json` | — | Output metadata as JSON (machine-readable) |

**Examples:**

```bash
xpkg info hello-2.12-1-x86_64.xp           # Human-readable metadata
xpkg info hello-2.12-1-x86_64.xp --files   # Include file listing
xpkg info hello-2.12-1-x86_64.xp --json    # JSON output for scripting
```

**Sample output:**

```
Name              : hello
Version           : 2.12-1
Description       : GNU Hello — the friendly greeter
Architecture      : x86_64
URL               : https://www.gnu.org/software/hello/
License           : GPL-3.0-or-later
Installed Size    : 48.2 KiB
Compressed Size   : 18.7 KiB
Build Date        : 2026-03-15 12:30:00 UTC
SHA-256           : a948904f2f0f479b...
Depends On        : glibc
Make Depends      : gcc  make
Optional Deps     : None
```

---

### `verify` — Verify Package Integrity

Verify the OpenPGP detached signature of a `.xp` package. Looks for a
`.xp.sig` file alongside the package.

```bash
xpkg verify <PACKAGE> [OPTIONS]
```

| Argument | Description |
|----------|-------------|
| `PACKAGE` | Path to the `.xp` package archive |

| Flag | Short | Value | Description |
|------|-------|-------|-------------|
| `--key` | `-k` | `PATH` | Path to a public key or keyring file |

**Examples:**

```bash
xpkg verify hello-2.12-1-x86_64.xp --key packager.pub
xpkg verify hello-2.12-1-x86_64.xp -k /etc/xpkg/trusted.gpg
```

See [Package Signing](SIGNING.md) for key generation and setup.

---

### `new` — Create an XBUILD Template

Generate a new XBUILD template directory for a package.

```bash
xpkg new <PKGNAME> [OPTIONS]
```

| Argument | Description |
|----------|-------------|
| `PKGNAME` | Name of the package to create a template for |

| Flag | Short | Value | Description |
|------|-------|-------|-------------|
| `--outdir` | `-o` | `PATH` | Output directory (default: `./<PKGNAME>/`) |

**Examples:**

```bash
xpkg new hello                  # Create hello/XBUILD
xpkg new mylib -o packages/     # Create packages/XBUILD
```

The generated XBUILD contains all sections with placeholder values and
comments explaining each field.

---

### `srcinfo` — Generate Source Info

Produce `.SRCINFO`-style output from a parsed XBUILD recipe. The recipe
is validated before generating the output.

```bash
xpkg srcinfo [OPTIONS]
```

| Flag | Short | Value | Description |
|------|-------|-------|-------------|
| `--file` | `-f` | `PATH` | Path to the XBUILD file (default: `./XBUILD`) |

**Examples:**

```bash
xpkg srcinfo                     # Generate from ./XBUILD
xpkg srcinfo -f path/to/XBUILD  # Generate from a specific file
xpkg srcinfo > .SRCINFO          # Write output to .SRCINFO
```

---

### `repo-add` — Add Package to Repository

Add a `.xp` package to a repository database. If the package already exists
in the database, the entry is updated. The ALPM files database
(`<repo>.files.tar.<ext>`) is updated with the package's file list and kept
next to the `.db` archive.

```bash
xpkg repo-add <DB> <PACKAGE> [OPTIONS]
```

| Argument | Description |
|----------|-------------|
| `DB` | Path to the repository database file (e.g. `myrepo.db.tar.zst`) |
| `PACKAGE` | Path to the `.xp` package to add |

| Flag | Value | Description |
|------|-------|-------------|
| `--sign` | — | Sign the database, the files database and the history index after modification |
| `--keep` | `N` | Keep at most `N` versions per package; `0` (default) disables pruning |

**Examples:**

```bash
xpkg repo-add myrepo.db.tar.zst hello-2.12-1-x86_64.xp
xpkg repo-add myrepo.db.tar.zst hello-2.12-1-x86_64.xp --sign
xpkg repo-add myrepo.db.tar.zst hello-2.12-2-x86_64.xp --keep 3
```

The database is created automatically if it does not exist. Supported formats:
`.db.tar.zst`, `.db.tar.gz`, `.db.tar.xz`.

**History index:** next to the database, `repo-add` maintains `history.json`
(schema 1) with every version available for each package (`version`,
`filename`, `sha256`, `builddate`, optional `sig` and `source` provenance).
Re-adding a version updates its entry instead of duplicating it. When a
signing key is configured (`sign_key`), or `--sign` is passed, the index is
signed as `history.json.sig`; otherwise an existing stale signature is
removed with a warning.

**Retention:** with `--keep N`, the `N` newest versions per package (by
`builddate`) and the `.xp`/`.sig` files of the version exposed by the
database are preserved; older files listed in `history.json` are deleted.
Files not present in the history index are never touched.

See [Repository Management](REPOSITORY.md) for hosting instructions.

---

### `repo-prune` — Prune Old Package Versions

Apply the version retention policy to an existing repository directory and
rewrite `history.json` accordingly.

```bash
xpkg repo-prune <DB> [OPTIONS]
```

| Argument | Description |
|----------|-------------|
| `DB` | Path to the repository database file (e.g. `myrepo.db.tar.zst`) |

| Flag | Value | Description |
|------|-------|-------------|
| `--keep` | `N` | Keep the `N` newest versions per package; `0` (default) keeps only the current one |
| `--dry-run` | — | Report what would be removed without deleting or rewriting anything |

**Examples:**

```bash
xpkg repo-prune myrepo.db.tar.zst --keep 3           # Keep the last 3 versions
xpkg repo-prune myrepo.db.tar.zst --keep 3 --dry-run # Preview the sweep
xpkg repo-prune myrepo.db.tar.zst                    # Keep only the current version
```

The version exposed by the database is never deleted, even if it falls
outside the retention window. If `history.json` is missing, it is seeded from
the database entries whose files exist in the repository directory. Stale
entries in the files database are dropped in the same sweep.

---

### `repo-remove` — Remove Package from Repository

Remove a package entry from a repository database by name. When a
`history.json` index exists next to the database it is kept in sync: versions
whose package file is gone and packages no longer listed in the database are
dropped (an old `history.json.sig` is removed if it cannot be regenerated).
The package is also dropped from the files database.

```bash
xpkg repo-remove <DB> <PKGNAME> [OPTIONS]
```

| Argument | Description |
|----------|-------------|
| `DB` | Path to the repository database file |
| `PKGNAME` | Name of the package to remove |

| Flag | Description |
|------|-------------|
| `--sign` | Sign the database and the files database after modification |

**Examples:**

```bash
xpkg repo-remove myrepo.db.tar.zst hello
xpkg repo-remove myrepo.db.tar.zst hello --sign
```

---

## Kavrion Packages

Build and inspect native Kavrion kernel (`kavrion-kernel`) and KMA module
(`kavrion-module-<name>`) packages. See the [Kavrion packaging guide](kavrion.md)
for the artifact layouts, metadata schema and validation rules.

### `kavrion kernel` — Build the Kavrion Kernel Package

Build a `kavrion-kernel` `.xp` from a directory containing `kernel.efi`,
`initramfs.cpio` and optional metadata. Missing metadata files use documented
defaults and are written into the package layout.

```bash
xpkg kavrion kernel --artifacts <DIR> --outdir <DIR> [OPTIONS]
```

| Flag | Short | Value | Description |
|------|-------|-------|-------------|
| `--artifacts` | — | `DIR` | Directory with `kernel.efi`, `initramfs.cpio`, optional `version`, `abi`, `arch`, `module-abi`, `pkgbase` |
| `--outdir` | `-o` | `DIR` | Output directory for the built `.xp` package |
| `--release` | — | `N` | Package release, `>= 1` (default: `1`) |
| `--sign` | — | — | Sign the package (requires `sign_key` in config) |

**Examples:**

```bash
xpkg kavrion kernel --artifacts artifacts --outdir out
xpkg kavrion kernel --artifacts artifacts --outdir out --release 3
xpkg kavrion kernel --artifacts artifacts --outdir out --sign
```

The package installs to `usr/lib/kavrion/kernel/<version>-kavrion/` and
provides `linux`, `kavrion-kernel-abi=<abi>` and
`kavrion-kernel=<version>-kavrion`. It conflicts with and replaces the listed
Linux kernel packages.

### `kavrion module` — Build a Kavrion Module Package

Build a `kavrion-module-<name>` `.xp` from a `.kmod` and a schema 1 TOML
metadata file. The `.kmod`/`.toml` stems must match the metadata `name`.

```bash
xpkg kavrion module --kmod <FILE> --meta <FILE> --outdir <DIR> [OPTIONS]
```

| Flag | Short | Value | Description |
|------|-------|-------|-------------|
| `--kmod` | — | `FILE` | KMA module artifact (`<name>.kmod`) |
| `--meta` | — | `FILE` | Schema 1 metadata (`<name>.toml`) |
| `--outdir` | `-o` | `DIR` | Output directory for the built `.xp` package |
| `--sign` | — | — | Sign the package (requires `sign_key` in config) |

**Examples:**

```bash
xpkg kavrion module --kmod virtio-net.kmod --meta virtio-net.toml --outdir out
xpkg kavrion module --kmod virtio-net.kmod --meta virtio-net.toml --outdir out --sign
```

The package installs to
`usr/lib/kavrion/modules/<kernel-release>/`, depends on
`kavrion-kernel=<kernel-release>`, and provides
`kavrion-module(<name>=<version>)`. TOML `depends` entries are mapped to
`kavrion-module-<dependency>` package dependencies.

### `kavrion inspect` — Validate a Kavrion Package

Validate a `.xp` package against the Kavrion kernel or module layout and print
its metadata, relations and artifacts.

```bash
xpkg kavrion inspect <PACKAGE> [OPTIONS]
```

| Argument | Description |
|----------|-------------|
| `PACKAGE` | Path to a `kavrion-kernel` or `kavrion-module-<name>` `.xp` archive |

| Flag | Description |
|------|-------------|
| `--json` | Output the inspection report as JSON |

**Examples:**

```bash
xpkg kavrion inspect out/kavrion-kernel-2.5.0-3-x86_64.xp
xpkg kavrion inspect out/kavrion-kernel-2.5.0-3-x86_64.xp --json
xpkg kavrion inspect out/kavrion-module-virtio-net-0.1.0-1-x86_64.xp
```

Inspection checks the fixed file layout, metadata consistency,
provides/depends/conflicts/replaces and artifact sizes. It does not parse the
`.kmod` ELF payload; the kernel loader remains authoritative for KMA.

---

## Exit Codes

| Code | Meaning |
|------|---------|
| `0` | Success |
| `1` | General error (invalid recipe, build failure, lint errors, bad signature) |
| `2` | Invalid usage (missing arguments, unknown flags) |

---

## Environment Variables

| Variable | Description |
|----------|-------------|
| `RUST_LOG` | Override tracing log level filter (e.g. `RUST_LOG=debug`) |
| `SOURCE_DATE_EPOCH` | Unix timestamp used for metadata `builddate` and tar entry mtimes |
| `PACKAGER` | Written to `.PKGINFO` `packager` (falls back to `xpkg <version>`) |
| `XDG_CACHE_HOME` | Base for the default source cache (`$XDG_CACHE_HOME/xpkg/sources`) |

During builds, these variables are set in the build environment:

| Variable | Description |
|----------|-------------|
| `PKGDIR` / `pkgdir` | Destination directory for installed files |
| `SRCDIR` / `srcdir` | Directory containing extracted source files |
| `pkgbase` | Base package name (single-package recipes: `pkgname`) |
| `BUILDDIR` | Top-level build directory |
| `startdir` | Directory containing the recipe |
| `MAKEFLAGS` | Make flags from config |
| `CFLAGS` | C compiler flags from config |
| `CXXFLAGS` | C++ compiler flags from config |
| `LDFLAGS` | Linker flags from config |

The lowercase spellings are the makepkg contract that real PKGBUILDs use.

---

## Configuration

xpkg reads its configuration from `~/.config/xpkg/xpkg.conf` (or the
path given via `--config`). See [`etc/xpkg.conf.example`](../etc/xpkg.conf.example)
for all available options.

Key configuration sections:

- **`[options]`** — builddir, outdir, sign, sign_key, compress method/level, strip_binaries, source_cache
- **`[environment]`** — MAKEFLAGS, CFLAGS, CXXFLAGS, LDFLAGS
- **`[lint]`** — enable/disable linting, strict mode
