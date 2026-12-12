//! Kavrion kernel and KMA module packaging.
//!
//! This module implements the packaging half of the Kavrion boot stack:
//!
//! - [`build_kernel_package`] turns a directory containing `kernel.efi` and
//!   `initramfs.cpio` (plus optional metadata) into a `kavrion-kernel` `.xp`.
//! - [`build_module_package`] turns a `.kmod` plus schema 1 TOML metadata into
//!   a `kavrion-module-<name>` `.xp`.
//! - [`inspect_package`] validates an existing `.xp` against the documented
//!   layouts and relations.
//!
//! The builders reuse [`crate::archive::create_package`], so the package
//! format, metadata generation and compression are identical to every other
//! xpkg package. They do not parse the `.kmod` ELF payload; the kernel loader
//! remains authoritative for KMA validation and signatures.

mod inspect;
mod kernel;
mod module;
mod types;
mod validate;

#[cfg(test)]
mod tests;

pub use inspect::inspect_package;
pub use kernel::build_kernel_package;
pub use module::build_module_package;
pub use types::{
    BuiltKavrionPackage, KavrionArtifact, KavrionInspection, KavrionKind, KernelInspection,
    ModuleAbi, ModuleInspection, ModuleMetadata, DEFAULT_ARCH, DEFAULT_KERNEL_ABI,
    DEFAULT_KERNEL_VERSION, DEFAULT_MODULE_ABI, DEFAULT_PKGBASE, DEFAULT_RELEASE, KAVRION_LICENSE,
    KERNEL_CONFLICTS, KERNEL_DIR, KERNEL_PACKAGE, KERNEL_RELEASE_SUFFIX, MAX_KMOD_SIZE, MODULE_DIR,
    MODULE_PACKAGE_PREFIX,
};
