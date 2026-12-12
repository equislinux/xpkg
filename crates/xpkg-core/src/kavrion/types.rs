//! Data types and constants for Kavrion kernel and module packages.
//!
//! The on-disk layouts are fixed by the Kavrion packaging policy:
//!
//! ```text
//! kavrion-kernel
//! └── usr/lib/kavrion/kernel/<version>-kavrion/
//!     ├── kernel.efi
//!     ├── initramfs.cpio
//!     ├── abi
//!     ├── arch
//!     ├── module-abi
//!     ├── pkgbase
//!     └── version
//!
//! kavrion-module-<name>
//! └── usr/lib/kavrion/modules/<kernel-release>/
//!     ├── <name>.kmod
//!     └── <name>.toml
//! ```
//!
//! The kernel release is the value reported by `uname -r`, i.e.
//! `<version>-kavrion`.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::archive::PackageOutput;
use crate::error::{XpkgError, XpkgResult};

/// Name of the Kavrion kernel package.
pub const KERNEL_PACKAGE: &str = "kavrion-kernel";

/// Package path prefix of the kernel artifact directory.
pub const KERNEL_DIR: &str = "usr/lib/kavrion/kernel";

/// Package path prefix of the KMA module directories.
pub const MODULE_DIR: &str = "usr/lib/kavrion/modules";

/// Suffix of the kernel release reported by `uname -r`.
pub const KERNEL_RELEASE_SUFFIX: &str = "-kavrion";

/// Prefix of a KMA module package name.
pub const MODULE_PACKAGE_PREFIX: &str = "kavrion-module-";

/// Default kernel version when the artifacts do not ship a `version` file.
pub const DEFAULT_KERNEL_VERSION: &str = "0.1.0";

/// Default kernel ABI number when the artifacts do not ship an `abi` file.
pub const DEFAULT_KERNEL_ABI: u32 = 1;

/// Default architecture when the artifacts do not ship an `arch` file.
pub const DEFAULT_ARCH: &str = "x86_64";

/// Default KMA ABI when the artifacts do not ship a `module-abi` file.
pub const DEFAULT_MODULE_ABI: (u16, u16) = (1, 0);

/// Default package base recorded in the kernel layout.
pub const DEFAULT_PKGBASE: &str = KERNEL_PACKAGE;

/// Default package release.
pub const DEFAULT_RELEASE: u32 = 1;

/// License recorded for generated Kavrion packages.
pub const KAVRION_LICENSE: &str = "GPL-3.0-or-later";

/// Maximum size accepted for a `.kmod` artifact (matches the kernel loader
/// limit documented in the KMA design).
pub const MAX_KMOD_SIZE: u64 = 32 * 1024 * 1024;

/// Maximum size accepted for a module TOML metadata file.
pub const MAX_MODULE_METADATA_SIZE: u64 = 1024 * 1024;

/// Maximum size accepted for kernel metadata files.
pub const MAX_KERNEL_METADATA_SIZE: u64 = 4096;

/// Linux kernel packages that `kavrion-kernel` conflicts with and replaces.
pub const KERNEL_CONFLICTS: &[&str] = &[
    "linux",
    "linux-lts",
    "linux-zen",
    "linux-hardened",
    "linux-rt",
    "linux-rt-lts",
];

/// Kind of Kavrion package.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum KavrionKind {
    /// The `kavrion-kernel` package.
    Kernel,
    /// A `kavrion-module-<name>` package.
    Module,
}

impl fmt::Display for KavrionKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Kernel => write!(f, "kernel"),
            Self::Module => write!(f, "module"),
        }
    }
}

/// KMA major/minor ABI version.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct ModuleAbi {
    /// Incompatible ABI generation.
    pub major: u16,
    /// Compatible ABI revision.
    pub minor: u16,
}

impl ModuleAbi {
    /// Parse `"<major>.<minor>"` (a bare `"<major>"` means minor 0).
    /// A leading `KMA` token is accepted so the kernel package's
    /// `module-abi` file (`KMA 1`) can be used directly.
    pub fn parse(raw: &str) -> XpkgResult<Self> {
        let raw = raw.trim();
        let raw = raw.strip_prefix("KMA").map(str::trim_start).unwrap_or(raw);
        if raw.is_empty() {
            return Err(XpkgError::Kavrion(
                "module ABI must not be empty; expected '<major>.<minor>'".into(),
            ));
        }

        let mut parts = raw.split('.');
        let major = parts.next().unwrap_or_default();
        let minor = parts.next();
        if parts.next().is_some() {
            return Err(XpkgError::Kavrion(format!(
                "invalid module ABI '{raw}': expected '<major>.<minor>'"
            )));
        }

        let major: u16 = major
            .parse()
            .map_err(|_| XpkgError::Kavrion(format!("invalid module ABI major in '{raw}'")))?;
        let minor: u16 = match minor {
            Some(value) => value
                .parse()
                .map_err(|_| XpkgError::Kavrion(format!("invalid module ABI minor in '{raw}'")))?,
            None => 0,
        };

        if major == 0 {
            return Err(XpkgError::Kavrion("module ABI major must be >= 1".into()));
        }

        Ok(Self { major, minor })
    }
}

impl fmt::Display for ModuleAbi {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}", self.major, self.minor)
    }
}

/// Module metadata schema 1, stored as `<name>.toml` next to the `.kmod`.
///
/// ```toml
/// schema = 1
/// name = "virtio-net"
/// version = "0.1.0"
/// release = 1
/// description = "Virtio network driver"
/// license = "GPL-3.0-or-later"
/// kernel = "0.1.0-kavrion"
/// abi_major = 1
/// abi_minor = 0
/// depends = []
/// params = []
/// ```
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModuleMetadata {
    /// Metadata schema. Only schema 1 is accepted.
    #[serde(default = "default_schema")]
    pub schema: u32,
    /// Module name (matches the `.kmod` file stem and package suffix).
    pub name: String,
    /// Module version.
    pub version: String,
    /// Package release.
    #[serde(default = "default_release")]
    pub release: u32,
    /// Short description.
    pub description: String,
    /// SPDX license expression.
    pub license: String,
    /// Kernel release this module was built for (`<version>-kavrion`).
    pub kernel: String,
    /// KMA ABI major.
    pub abi_major: u16,
    /// KMA ABI minor.
    pub abi_minor: u16,
    /// Other KMA modules this module depends on.
    #[serde(default)]
    pub depends: Vec<String>,
    /// Opaque module parameter declarations.
    #[serde(default)]
    pub params: Vec<String>,
}

fn default_schema() -> u32 {
    1
}

fn default_release() -> u32 {
    DEFAULT_RELEASE
}

/// A payload artifact listed by `xpkg kavrion inspect`.
#[derive(Debug, Clone, Serialize)]
pub struct KavrionArtifact {
    /// Path relative to the package root.
    pub path: String,
    /// Uncompressed size in bytes.
    pub size: u64,
}

/// Result of inspecting a `kavrion-kernel` package.
#[derive(Debug, Clone, Serialize)]
pub struct KernelInspection {
    /// Package filename.
    pub package: String,
    /// Package name (`kavrion-kernel`).
    pub name: String,
    /// Kernel version without the `-kavrion` suffix.
    pub version: String,
    /// Package release.
    pub release: String,
    /// Package architecture.
    pub arch: String,
    /// Package description.
    pub description: String,
    /// Package license.
    pub license: String,
    /// Kernel installation directory name (`<version>-kavrion`).
    pub kernel_release: String,
    /// Kernel package ABI number.
    pub kernel_abi: u32,
    /// KMA module ABI.
    pub module_abi: ModuleAbi,
    /// Package base recorded in the layout.
    pub pkgbase: String,
    /// Virtual packages provided by the package.
    pub provides: Vec<String>,
    /// Runtime dependencies.
    pub depends: Vec<String>,
    /// Conflicting packages.
    pub conflicts: Vec<String>,
    /// Replaced packages.
    pub replaces: Vec<String>,
    /// Kernel artifacts with their uncompressed sizes.
    pub artifacts: Vec<KavrionArtifact>,
}

/// Result of inspecting a `kavrion-module-<name>` package.
#[derive(Debug, Clone, Serialize)]
pub struct ModuleInspection {
    /// Package filename.
    pub package: String,
    /// Module name (without the package prefix).
    pub name: String,
    /// Module version.
    pub version: String,
    /// Package release.
    pub release: String,
    /// Package architecture.
    pub arch: String,
    /// Package description.
    pub description: String,
    /// Package license.
    pub license: String,
    /// Kernel release the module was built for.
    pub kernel: String,
    /// KMA ABI major.
    pub abi_major: u16,
    /// KMA ABI minor.
    pub abi_minor: u16,
    /// Other KMA modules declared by the TOML metadata.
    pub module_depends: Vec<String>,
    /// Opaque parameter declarations from the TOML metadata.
    pub parameters: Vec<String>,
    /// Virtual packages provided by the package.
    pub provides: Vec<String>,
    /// Runtime dependencies.
    pub depends: Vec<String>,
    /// Conflicting packages.
    pub conflicts: Vec<String>,
    /// Replaced packages.
    pub replaces: Vec<String>,
    /// Module artifacts with their uncompressed sizes.
    pub artifacts: Vec<KavrionArtifact>,
}

/// Validated Kavrion package, either kernel or module.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum KavrionInspection {
    /// `kavrion-kernel` package.
    Kernel(KernelInspection),
    /// `kavrion-module-<name>` package.
    Module(ModuleInspection),
}

/// A package produced by the Kavrion builders.
#[derive(Debug)]
pub struct BuiltKavrionPackage {
    /// Package kind.
    pub kind: KavrionKind,
    /// Package name.
    pub package_name: String,
    /// Package version.
    pub version: String,
    /// Package release.
    pub release: u32,
    /// Kavrion directory inside the package.
    pub layout: String,
    /// Archive output details.
    pub output: PackageOutput,
}
