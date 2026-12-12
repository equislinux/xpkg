# Kavrion Kernel and Module Packaging

`xpkg` can build and inspect the two native Kavrion package families:

- `kavrion-kernel` — the kernel payload, initramfs and boot metadata;
- `kavrion-module-<name>` — a KMA (Kavrion Module ABI) `.kmod` plus its TOML
  metadata.

Both use the normal `.xp` archive format (`.PKGINFO`, `.BUILDINFO`, `.MTREE`
and the package file tree), so `xpkg info`, `xpkg lint`, `xpkg repo-add` and
`xpm` work without special archive handling. The Kavrion support is additive:
it only maps the Kavrion layouts onto the existing package builder.

The commands are packaging-level. They validate paths, names, sizes and
metadata, but **do not parse the `.kmod` ELF payload**. The kernel loader is
authoritative for `.kma.meta`, `.kma.signature`, relocations, ABI and symbol
validation.

---

## Quick Start

```bash
# Build the kernel package from a directory of artifacts.
xpkg kavrion kernel \
  --artifacts ./artifacts \
  --outdir ./out \
  --release 1

# Build a module package from a .kmod and its TOML metadata.
xpkg kavrion module \
  --kmod ./virtio-net.kmod \
  --meta ./virtio-net.toml \
  --outdir ./out

# Validate the result.
xpkg kavrion inspect ./out/kavrion-kernel-0.1.0-1-x86_64.xp
xpkg kavrion inspect ./out/kavrion-module-virtio-net-0.1.0-1-x86_64.xp --json
xpkg info --files ./out/kavrion-kernel-0.1.0-1-x86_64.xp
```

---

## Kernel Packages

### Input directory

`xpkg kavrion kernel --artifacts <DIR>` reads a flat directory:

```text
artifacts/
├── kernel.efi          # required, non-empty
├── initramfs.cpio      # required, non-empty
├── version             # optional, default 0.1.0
├── abi                 # optional, default 1
├── arch                # optional, default x86_64
├── module-abi          # optional, default 1.0
└── pkgbase             # optional, default kavrion-kernel
```

All artifacts must be regular files; symlinks, directories and empty files are
rejected. Optional metadata files are read as trimmed single-line text.

| File | Default | Validation |
|------|---------|------------|
| `version` | `0.1.0` | Bare version; starts alphanumeric; `A-Z a-z 0-9 . _ + : ~`; no `-` |
| `abi` | `1` | Integer `>= 1` |
| `arch` | `x86_64` | Lowercase `a-z 0-9 _`, starts alphanumeric |
| `module-abi` | `1.0` | `KMA <major>[.<minor>]`, `<major>.<minor>` or bare major; major `>= 1` |
| `pkgbase` | `kavrion-kernel` | Package-name syntax; recorded for inspection |

`version` must not include the `-kavrion` suffix. The package directory is
built as `<version>-kavrion`, which is the kernel release reported by
`uname -r`.

### Package layout

```text
kavrion-kernel-<version>-<release>-<arch>.xp
├── .PKGINFO
├── .BUILDINFO
├── .MTREE
└── usr/lib/kavrion/kernel/<version>-kavrion/
    ├── kernel.efi
    ├── initramfs.cpio
    ├── abi
    ├── arch
    ├── module-abi
    ├── pkgbase
    └── version
```

Metadata files are regenerated in normalized form (`value` plus a trailing
newline) even when the input directory omitted them. `kernel.efi` and
`initramfs.cpio` are copied byte for byte with mode `0644`.

### Package metadata

| Field | Value |
|-------|-------|
| `pkgname` | `kavrion-kernel` |
| `pkgver` | `<version>-<release>` |
| `license` | `GPL-3.0-or-later` |
| `arch` | Value from the `arch` artifact (default `x86_64`) |
| `provides` | `linux`, `kavrion-kernel-abi=<abi>`, `kavrion-kernel=<version>-kavrion` |
| `conflict` | `linux`, `linux-lts`, `linux-zen`, `linux-hardened`, `linux-rt`, `linux-rt-lts` |
| `replaces` | The same six Linux kernel packages |
| `optdepend` | `linux-firmware: firmware for real hardware` |

The explicit `kavrion-kernel=<version>-kavrion` provide is what module
packages depend on. The implicit package self-provide remains
`kavrion-kernel=<version>-<release>`.

`pkgbase` is copied into the layout for provenance and inspection. It does
not rename the package: the package name is always `kavrion-kernel`.

### Example

```bash
mkdir -p artifacts out
printf 'kernel payload' > artifacts/kernel.efi
printf 'initramfs payload' > artifacts/initramfs.cpio
printf '2.5.0\n' > artifacts/version
printf '4\n' > artifacts/abi
printf '1.5\n' > artifacts/module-abi

xpkg kavrion kernel --artifacts artifacts --outdir out --release 3
# out/kavrion-kernel-2.5.0-3-x86_64.xp
```

---

## Module Packages

### Metadata schema 1

The TOML file is stored next to the `.kmod` in the package. Schema 1 is:

```toml
schema = 1                       # optional, must be 1
name = "virtio-net"
version = "0.1.0"
release = 1                      # optional, default 1
description = "Virtio network driver"
license = "GPL-3.0-or-later"
kernel = "2.5.0-kavrion"
abi_major = 1
abi_minor = 5
depends = ["net-core>=0.1.0"]    # optional
params = ["queues=4"]            # optional
```

| Field | Type | Required | Rules |
|-------|------|----------|-------|
| `schema` | integer | no | Defaults to `1`; any other value is rejected |
| `name` | string | yes | Package-name syntax, lowercase, `<= 64` chars |
| `version` | string | yes | Package-version syntax, no `-`, `<= 128` chars |
| `release` | integer | no | Defaults to `1`; must be `>= 1` |
| `description` | string | yes | Non-empty single line, `<= 512` chars |
| `license` | string | yes | Non-empty single line, `<= 128` chars |
| `kernel` | string | yes | Kernel release ending in `-kavrion`; bare version must be valid |
| `abi_major` | integer | yes | `>= 1` |
| `abi_minor` | integer | yes | `0..=65535` |
| `depends` | array of strings | no | Other KMA module names with optional version constraints |
| `params` | array of strings | no | Opaque non-empty single-line declarations, `<= 512` chars |

Unknown fields are rejected so typos do not silently disappear. Dependency
entries accept `name`, `name=version`, `name>=version`, `name<=version`,
`name>version` and `name<version`. They are emitted as package dependencies on
`kavrion-module-<name>`; a module cannot depend on itself and duplicate
dependency names are rejected. `params` is not interpreted by `xpkg`; it is
carried in the TOML for the kernel and tooling.

### Input files

The `.kmod` and TOML stems must match the metadata `name`:

```text
virtio-net.kmod
virtio-net.toml
```

The `.kmod` must be a regular non-empty file no larger than 32 MiB (the KMA
loader limit). The TOML must be a regular file no larger than 1 MiB. File
extensions are checked (`.kmod`, `.toml`) and so are the stems.

### Package layout

```text
kavrion-module-<name>-<version>-<release>-x86_64.xp
├── .PKGINFO
├── .BUILDINFO
├── .MTREE
└── usr/lib/kavrion/modules/<kernel-release>/
    ├── <name>.kmod
    └── <name>.toml
```

Both artifacts are copied with mode `0644`; the TOML is preserved verbatim.

### Package metadata

| Field | Value |
|-------|-------|
| `pkgname` | `kavrion-module-<name>` |
| `pkgver` | `<version>-<release>` |
| `arch` | `x86_64` (KMA schema 1) |
| `license` | Value from the TOML `license` |
| `provides` | `kavrion-module(<name>=<version>)` |
| `depend` | `kavrion-kernel=<kernel-release>` |
| `depend` | `kavrion-module-<dependency>` for each TOML `depends` entry |

Example `.PKGINFO` relations:

```text
provides = kavrion-module(virtio-net=0.1.0)
depend = kavrion-kernel=2.5.0-kavrion
depend = kavrion-module-net-core>=0.1.0
```

### Example

```bash
printf 'synthetic kmod payload' > virtio-net.kmod
cat > virtio-net.toml <<'EOF'
schema = 1
name = "virtio-net"
version = "0.1.0"
release = 1
description = "Virtio network driver"
license = "GPL-3.0-or-later"
kernel = "2.5.0-kavrion"
abi_major = 1
abi_minor = 5
EOF

xpkg kavrion module \
  --kmod virtio-net.kmod \
  --meta virtio-net.toml \
  --outdir out
# out/kavrion-module-virtio-net-0.1.0-1-x86_64.xp
```

---

## Inspecting Packages

`xpkg kavrion inspect <PACKAGE>` accepts a kernel or module `.xp` and prints a
human-readable report. `--json` emits the same data as JSON.

```bash
xpkg kavrion inspect out/kavrion-kernel-2.5.0-3-x86_64.xp
xpkg kavrion inspect out/kavrion-module-virtio-net-0.1.0-1-x86_64.xp --json
```

For a kernel package it validates:

- the package name is exactly `kavrion-kernel`;
- `.PKGINFO` exists and has a valid `pkgname`/`pkgver`;
- there is exactly one `usr/lib/kavrion/kernel/<version>-kavrion/` directory;
- the directory contains exactly `kernel.efi`, `initramfs.cpio`, `version`,
  `abi`, `arch`, `module-abi` and `pkgbase`, all non-empty;
- `version`, `abi`, `arch`, `module-abi` and `pkgbase` are valid and agree
  with the directory name and `.PKGINFO`;
- `provides` includes `linux`, `kavrion-kernel-abi=<abi>` and
  `kavrion-kernel=<version>-kavrion`;
- `conflicts` and `replaces` include the six Linux kernel packages.

For a module package it validates:

- the package name is `kavrion-module-<name>` and `<name>` is valid;
- there is exactly one `usr/lib/kavrion/modules/<kernel-release>/` directory;
- the directory contains exactly `<name>.kmod` and `<name>.toml`;
- the `.kmod` is non-empty and within the 32 MiB limit;
- the TOML is valid schema 1 and its name, version, release and kernel agree
  with the package;
- `provides` includes `kavrion-module(<name>=<version>)`;
- `depends` includes `kavrion-kernel=<kernel-release>` and every dependency
  mapped from the TOML `depends` array.

Archive paths must be relative and must not contain `..`; duplicate regular
file entries are rejected. Files outside the Kavrion directories are allowed
(for example documentation), but extra files inside the kernel or module
directory are rejected because the layout is fixed.

JSON output has a top-level `kind` field (`kernel` or `module`), common
metadata fields, the relation lists and an `artifacts` array:

```json
{
  "kind": "module",
  "package": "kavrion-module-virtio-net-0.1.0-1-x86_64.xp",
  "name": "virtio-net",
  "version": "0.1.0",
  "release": "1",
  "kernel": "2.5.0-kavrion",
  "abi_major": 1,
  "abi_minor": 5,
  "provides": ["kavrion-module(virtio-net=0.1.0)"],
  "depends": ["kavrion-kernel=2.5.0-kavrion"],
  "artifacts": [
    {
      "path": "usr/lib/kavrion/modules/2.5.0-kavrion/virtio-net.kmod",
      "size": 21
    },
    {
      "path": "usr/lib/kavrion/modules/2.5.0-kavrion/virtio-net.toml",
      "size": 240
    }
  ]
}
```

---

## Signing

`--sign` uses the existing OpenPGP package signing path and the `sign_key`
configured in `xpkg.conf`. It produces a detached `<package>.xp.sig`. xpkg
does not generate keys and does not sign the `.kmod` itself; KMA Ed25519
signatures inside the module are produced by the Kavrion module tooling and
verified by the kernel.

```bash
xpkg kavrion kernel --artifacts artifacts --outdir out --sign
xpkg kavrion module --kmod demo.kmod --meta demo.toml --outdir out --sign
```

If `--sign` is passed without `sign_key`, the command fails before producing a
signature. As with `xpkg build`, signing also happens when `sign = true` is
set in the configuration. Tests can omit signing entirely.

---

## Limits and Responsibilities

- **Packaging only.** xpkg does not parse ELF headers, `.kma.meta`,
  `.kma.signature`, relocations or symbols. `kavrion-module`/the kernel
  loader remain responsible for those checks.
- **No module index.** `modules.dep` generation is not part of packaging. It
  is produced by the module tooling or an xpm action, not by xpkg.
- **No network.** The Kavrion commands only read local artifacts.
- **Fixed layouts.** The paths above are the schema-1 contract. Extra files
  inside the kernel or module directory are rejected by `inspect`.
- **Architectures.** Module packages are `x86_64` (KMA schema 1). Kernel
  packages use the `arch` artifact, defaulting to `x86_64`.
- **Versions.** Hyphens are not allowed in `version` or in the bare kernel
  version because `pkgver-pkgrel` uses `-` as its separator. Use forms such
  as `1.2.3rc1` instead of `1.2.3-rc1`.
- **`pkgbase` is informational.** It does not rename the kernel package.
- **Boot integration is out of scope.** KBI creation, boot entries,
  generations and rollback are handled by `x` and `xpm`, not by xpkg.

---

## Integration with xpm

`xpm` installs the produced `.xp` packages like any other package. The
Kavrion paths are inside `/usr/lib/kavrion/`, so Arch `mkinitcpio`/`depmod`
hooks are not triggered by the installed layout. The package relations let
the resolver:

- satisfy `depends=('linux')` with `kavrion-kernel` through the `linux`
  provide;
- keep Linux kernel packages out through the conflicts/replaces list;
- tie a module to the exact kernel release through
  `kavrion-kernel=<version>-kavrion`;
- identify module packages through `kavrion-module(<name>=<version>)`.

`xpkg info --files` lists the installed layout for auditing, and
`xpkg kavrion inspect` revalidates it without installing.
