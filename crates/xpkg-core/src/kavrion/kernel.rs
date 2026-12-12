//! Build `kavrion-kernel` packages from a directory of kernel artifacts.

use std::fs;
use std::path::{Path, PathBuf};

use crate::archive::create_package;
use crate::config::XpkgConfig;
use crate::error::{XpkgError, XpkgResult};
use crate::kavrion::types::{
    BuiltKavrionPackage, KavrionKind, ModuleAbi, DEFAULT_ARCH, DEFAULT_KERNEL_ABI,
    DEFAULT_KERNEL_VERSION, DEFAULT_MODULE_ABI, DEFAULT_PKGBASE, KAVRION_LICENSE, KERNEL_CONFLICTS,
    KERNEL_DIR, KERNEL_PACKAGE, KERNEL_RELEASE_SUFFIX, MAX_KERNEL_METADATA_SIZE,
};
use crate::kavrion::validate::{
    validate_arch, validate_kernel_release, validate_name, validate_version,
};
use crate::metadata::BuildProvenance;
use crate::recipe::{BuildSection, DependencySection, PackageSection, Recipe, SourceSection};

/// Kernel artifacts loaded from the input directory.
#[derive(Debug, Clone)]
struct KernelArtifacts {
    kernel_efi: PathBuf,
    initramfs: PathBuf,
    version: String,
    abi: u32,
    arch: String,
    module_abi: ModuleAbi,
    pkgbase: String,
}

impl KernelArtifacts {
    /// Load and validate the artifacts directory.
    ///
    /// Required files: `kernel.efi`, `initramfs.cpio`.
    /// Optional metadata: `version`, `abi`, `arch`, `module-abi`, `pkgbase`.
    fn load(dir: &Path) -> XpkgResult<Self> {
        if !dir.is_dir() {
            return Err(XpkgError::Kavrion(format!(
                "kernel artifacts directory '{}' does not exist or is not a directory",
                dir.display()
            )));
        }

        let kernel_efi = required_artifact(dir, "kernel.efi")?;
        let initramfs = required_artifact(dir, "initramfs.cpio")?;

        let version = match read_optional_text(dir, "version", MAX_KERNEL_METADATA_SIZE)? {
            Some(value) => {
                if value.ends_with(KERNEL_RELEASE_SUFFIX) {
                    return Err(XpkgError::Kavrion(format!(
                        "kernel metadata 'version' must contain the bare version without \
                         the '{KERNEL_RELEASE_SUFFIX}' suffix (got '{value}')"
                    )));
                }
                validate_version(&value, "kernel version")?;
                value
            }
            None => DEFAULT_KERNEL_VERSION.to_string(),
        };

        let abi = match read_optional_text(dir, "abi", MAX_KERNEL_METADATA_SIZE)? {
            Some(value) => {
                let parsed: u32 = value.parse().map_err(|_| {
                    XpkgError::Kavrion(format!("invalid kernel ABI '{value}': expected an integer"))
                })?;
                if parsed == 0 {
                    return Err(XpkgError::Kavrion(
                        "kernel ABI must be an integer >= 1".into(),
                    ));
                }
                parsed
            }
            None => DEFAULT_KERNEL_ABI,
        };

        let arch = match read_optional_text(dir, "arch", MAX_KERNEL_METADATA_SIZE)? {
            Some(value) => {
                validate_arch(&value)?;
                value
            }
            None => DEFAULT_ARCH.to_string(),
        };

        let module_abi = match read_optional_text(dir, "module-abi", MAX_KERNEL_METADATA_SIZE)? {
            Some(value) => ModuleAbi::parse(&value)?,
            None => ModuleAbi {
                major: DEFAULT_MODULE_ABI.0,
                minor: DEFAULT_MODULE_ABI.1,
            },
        };

        let pkgbase = match read_optional_text(dir, "pkgbase", MAX_KERNEL_METADATA_SIZE)? {
            Some(value) => {
                validate_name(&value, "pkgbase")?;
                value
            }
            None => DEFAULT_PKGBASE.to_string(),
        };

        Ok(Self {
            kernel_efi,
            initramfs,
            version,
            abi,
            arch,
            module_abi,
            pkgbase,
        })
    }

    /// Installation directory name (`<version>-kavrion`).
    fn release_name(&self) -> String {
        format!("{}{KERNEL_RELEASE_SUFFIX}", self.version)
    }
}

/// Build a `.xp` package named `kavrion-kernel`.
///
/// The package contains the kernel payload and normalized metadata under
/// `usr/lib/kavrion/kernel/<version>-kavrion/`. Missing metadata files fall
/// back to documented defaults.
pub fn build_kernel_package(
    config: &XpkgConfig,
    artifacts_dir: &Path,
    outdir: &Path,
    release: u32,
) -> XpkgResult<BuiltKavrionPackage> {
    if release == 0 {
        return Err(XpkgError::Kavrion(
            "package release must be an integer >= 1".into(),
        ));
    }

    let artifacts = KernelArtifacts::load(artifacts_dir)?;
    let kernel_release = artifacts.release_name();
    validate_kernel_release(&kernel_release)?;

    let temp = tempfile::tempdir()?;
    let pkgdir = temp.path().join("pkg");
    let kernel_dir = pkgdir.join(KERNEL_DIR).join(&kernel_release);
    fs::create_dir_all(&kernel_dir).map_err(|e| {
        XpkgError::Kavrion(format!(
            "failed to create staging directory '{}': {e}",
            kernel_dir.display()
        ))
    })?;

    copy_artifact(&artifacts.kernel_efi, &kernel_dir.join("kernel.efi"))?;
    copy_artifact(&artifacts.initramfs, &kernel_dir.join("initramfs.cpio"))?;

    write_metadata(&kernel_dir.join("version"), &artifacts.version)?;
    write_metadata(&kernel_dir.join("abi"), &artifacts.abi.to_string())?;
    write_metadata(&kernel_dir.join("arch"), &artifacts.arch)?;
    write_metadata(
        &kernel_dir.join("module-abi"),
        &artifacts.module_abi.to_string(),
    )?;
    write_metadata(&kernel_dir.join("pkgbase"), &artifacts.pkgbase)?;

    let recipe = kernel_recipe(&artifacts, release);
    let output = create_package(
        config,
        &recipe,
        &pkgdir,
        outdir,
        &BuildProvenance::default(),
    )?;

    Ok(BuiltKavrionPackage {
        kind: KavrionKind::Kernel,
        package_name: KERNEL_PACKAGE.to_string(),
        version: artifacts.version.clone(),
        release,
        layout: format!("{KERNEL_DIR}/{kernel_release}"),
        output,
    })
}

fn kernel_recipe(artifacts: &KernelArtifacts, release: u32) -> Recipe {
    let kernel_release = artifacts.release_name();

    Recipe {
        package: PackageSection {
            name: KERNEL_PACKAGE.to_string(),
            version: artifacts.version.clone(),
            release,
            description: format!(
                "Kavrion kernel {} (KMA {})",
                artifacts.version, artifacts.module_abi
            ),
            url: None,
            license: vec![KAVRION_LICENSE.to_string()],
            arch: vec![artifacts.arch.clone()],
            provides: vec![
                "linux".to_string(),
                format!("kavrion-kernel-abi={}", artifacts.abi),
                format!("kavrion-kernel={kernel_release}"),
            ],
            conflicts: KERNEL_CONFLICTS
                .iter()
                .map(|name| (*name).to_string())
                .collect(),
            replaces: KERNEL_CONFLICTS
                .iter()
                .map(|name| (*name).to_string())
                .collect(),
            backup: Vec::new(),
        },
        dependencies: DependencySection {
            optdepends: vec!["linux-firmware: firmware for real hardware".to_string()],
            ..DependencySection::default()
        },
        source: SourceSection::default(),
        build: BuildSection::default(),
    }
}

// ── Artifact helpers ────────────────────────────────────────────────────────

fn required_artifact(dir: &Path, name: &str) -> XpkgResult<PathBuf> {
    let path = dir.join(name);
    let meta = fs::symlink_metadata(&path).map_err(|e| {
        XpkgError::Kavrion(format!(
            "missing required kernel artifact '{}': {e}",
            path.display()
        ))
    })?;

    if !meta.file_type().is_file() {
        return Err(XpkgError::Kavrion(format!(
            "kernel artifact '{}' must be a regular file",
            path.display()
        )));
    }
    if meta.len() == 0 {
        return Err(XpkgError::Kavrion(format!(
            "kernel artifact '{}' is empty",
            path.display()
        )));
    }

    Ok(path)
}

fn read_optional_text(dir: &Path, name: &str, max_size: u64) -> XpkgResult<Option<String>> {
    let path = dir.join(name);
    let meta = match fs::symlink_metadata(&path) {
        Ok(meta) => meta,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => {
            return Err(XpkgError::Kavrion(format!(
                "failed to inspect kernel metadata '{}': {e}",
                path.display()
            )));
        }
    };

    if !meta.file_type().is_file() {
        return Err(XpkgError::Kavrion(format!(
            "kernel metadata '{}' must be a regular file",
            path.display()
        )));
    }
    if meta.len() > max_size {
        return Err(XpkgError::Kavrion(format!(
            "kernel metadata '{}' is larger than {max_size} bytes",
            path.display()
        )));
    }

    let content = fs::read_to_string(&path).map_err(|e| {
        XpkgError::Kavrion(format!(
            "failed to read kernel metadata '{}': {e}",
            path.display()
        ))
    })?;
    let trimmed = content.trim();
    if trimmed.is_empty() {
        return Err(XpkgError::Kavrion(format!(
            "kernel metadata '{}' is empty",
            path.display()
        )));
    }
    if trimmed.contains('\n') || trimmed.contains('\r') {
        return Err(XpkgError::Kavrion(format!(
            "kernel metadata '{}' must contain a single line",
            path.display()
        )));
    }

    Ok(Some(trimmed.to_string()))
}

fn copy_artifact(src: &Path, dst: &Path) -> XpkgResult<()> {
    fs::copy(src, dst).map_err(|e| {
        XpkgError::Kavrion(format!(
            "failed to copy '{}' to '{}': {e}",
            src.display(),
            dst.display()
        ))
    })?;
    set_mode_0644(dst)
}

fn write_metadata(path: &Path, value: &str) -> XpkgResult<()> {
    fs::write(path, format!("{value}\n"))
        .map_err(|e| XpkgError::Kavrion(format!("failed to write '{}': {e}", path.display())))?;
    set_mode_0644(path)
}

#[cfg(unix)]
fn set_mode_0644(path: &Path) -> XpkgResult<()> {
    use std::os::unix::fs::PermissionsExt;

    fs::set_permissions(path, fs::Permissions::from_mode(0o644)).map_err(|e| {
        XpkgError::Kavrion(format!(
            "failed to set permissions on '{}': {e}",
            path.display()
        ))
    })
}

#[cfg(not(unix))]
fn set_mode_0644(_path: &Path) -> XpkgResult<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kavrion::inspect::inspect_package;
    use crate::kavrion::types::KavrionInspection;
    use crate::repo::{list_package_files, read_pkginfo};

    fn write_artifacts(dir: &Path, metadata: &[(&str, &str)]) {
        fs::create_dir_all(dir).unwrap();
        fs::write(dir.join("kernel.efi"), b"synthetic kernel payload").unwrap();
        fs::write(dir.join("initramfs.cpio"), b"synthetic initramfs").unwrap();
        for (name, value) in metadata {
            fs::write(dir.join(name), format!("{value}\n")).unwrap();
        }
    }

    #[test]
    fn builds_kernel_with_defaults() {
        let tmp = tempfile::tempdir().unwrap();
        let artifacts = tmp.path().join("artifacts");
        let out = tmp.path().join("out");
        write_artifacts(&artifacts, &[]);

        let built = build_kernel_package(&XpkgConfig::default(), &artifacts, &out, 1).unwrap();

        assert_eq!(built.kind, KavrionKind::Kernel);
        assert_eq!(built.package_name, "kavrion-kernel");
        assert_eq!(built.output.filename, "kavrion-kernel-0.1.0-1-x86_64.xp");
        assert_eq!(built.layout, "usr/lib/kavrion/kernel/0.1.0-kavrion");
        assert!(built.output.archive_path.exists());

        let pkginfo = read_pkginfo(&built.output.archive_path).unwrap();
        assert!(pkginfo.contains("pkgname = kavrion-kernel\n"), "{pkginfo}");
        assert!(pkginfo.contains("pkgver = 0.1.0-1\n"), "{pkginfo}");
        assert!(pkginfo.contains("provides = linux\n"), "{pkginfo}");
        assert!(
            pkginfo.contains("provides = kavrion-kernel-abi=1\n"),
            "{pkginfo}"
        );
        assert!(
            pkginfo.contains("provides = kavrion-kernel=0.1.0-kavrion\n"),
            "{pkginfo}"
        );
        for conflict in KERNEL_CONFLICTS {
            assert!(
                pkginfo.contains(&format!("conflict = {conflict}\n")),
                "missing conflict {conflict}: {pkginfo}"
            );
            assert!(
                pkginfo.contains(&format!("replaces = {conflict}\n")),
                "missing replaces {conflict}: {pkginfo}"
            );
        }

        let files = list_package_files(&built.output.archive_path).unwrap();
        for required in [
            "usr/lib/kavrion/kernel/0.1.0-kavrion/kernel.efi",
            "usr/lib/kavrion/kernel/0.1.0-kavrion/initramfs.cpio",
            "usr/lib/kavrion/kernel/0.1.0-kavrion/version",
            "usr/lib/kavrion/kernel/0.1.0-kavrion/abi",
            "usr/lib/kavrion/kernel/0.1.0-kavrion/arch",
            "usr/lib/kavrion/kernel/0.1.0-kavrion/module-abi",
            "usr/lib/kavrion/kernel/0.1.0-kavrion/pkgbase",
        ] {
            assert!(files.iter().any(|f| f == required), "missing {required}");
        }

        match inspect_package(&built.output.archive_path).unwrap() {
            KavrionInspection::Kernel(info) => {
                assert_eq!(info.version, "0.1.0");
                assert_eq!(info.kernel_release, "0.1.0-kavrion");
                assert_eq!(info.kernel_abi, 1);
                assert_eq!(info.module_abi, ModuleAbi { major: 1, minor: 0 });
                assert_eq!(info.pkgbase, "kavrion-kernel");
            }
            KavrionInspection::Module(_) => panic!("expected kernel inspection"),
        }
    }

    #[test]
    fn builds_kernel_with_custom_metadata() {
        let tmp = tempfile::tempdir().unwrap();
        let artifacts = tmp.path().join("artifacts");
        let out = tmp.path().join("out");
        write_artifacts(
            &artifacts,
            &[
                ("version", "2.4.1"),
                ("abi", "3"),
                ("arch", "aarch64"),
                ("module-abi", "2.1"),
                ("pkgbase", "kavrion-kernel-test"),
            ],
        );

        let built = build_kernel_package(&XpkgConfig::default(), &artifacts, &out, 7).unwrap();
        assert_eq!(built.output.filename, "kavrion-kernel-2.4.1-7-aarch64.xp");

        let pkginfo = read_pkginfo(&built.output.archive_path).unwrap();
        assert!(
            pkginfo.contains("provides = kavrion-kernel-abi=3\n"),
            "{pkginfo}"
        );
        assert!(
            pkginfo.contains("provides = kavrion-kernel=2.4.1-kavrion\n"),
            "{pkginfo}"
        );
        assert!(pkginfo.contains("arch = aarch64\n"), "{pkginfo}");

        match inspect_package(&built.output.archive_path).unwrap() {
            KavrionInspection::Kernel(info) => {
                assert_eq!(info.version, "2.4.1");
                assert_eq!(info.release, "7");
                assert_eq!(info.arch, "aarch64");
                assert_eq!(info.kernel_abi, 3);
                assert_eq!(info.module_abi, ModuleAbi { major: 2, minor: 1 });
                assert_eq!(info.pkgbase, "kavrion-kernel-test");
            }
            KavrionInspection::Module(_) => panic!("expected kernel inspection"),
        }
    }

    #[test]
    fn rejects_missing_artifacts() {
        let tmp = tempfile::tempdir().unwrap();
        let artifacts = tmp.path().join("artifacts");
        fs::create_dir_all(&artifacts).unwrap();
        fs::write(artifacts.join("initramfs.cpio"), b"initramfs").unwrap();

        let err = build_kernel_package(
            &XpkgConfig::default(),
            &artifacts,
            &tmp.path().join("out"),
            1,
        )
        .unwrap_err();
        assert!(format!("{err}").contains("kernel.efi"), "{err}");
    }

    #[test]
    fn rejects_empty_artifacts() {
        let tmp = tempfile::tempdir().unwrap();
        let artifacts = tmp.path().join("artifacts");
        write_artifacts(&artifacts, &[]);
        fs::write(artifacts.join("initramfs.cpio"), b"").unwrap();

        let err = build_kernel_package(
            &XpkgConfig::default(),
            &artifacts,
            &tmp.path().join("out"),
            1,
        )
        .unwrap_err();
        assert!(format!("{err}").contains("is empty"), "{err}");
    }

    #[test]
    fn rejects_invalid_metadata() {
        let tmp = tempfile::tempdir().unwrap();
        let out = tmp.path().join("out");

        let cases: &[(&str, &str)] = &[
            ("version", "1.0.0-kavrion"),
            ("version", "1.0.0-rc1"),
            ("abi", "0"),
            ("abi", "one"),
            ("arch", "X86_64"),
            ("module-abi", "1.2.3"),
            ("module-abi", "0.1"),
            ("pkgbase", "../evil"),
        ];

        for (name, value) in cases {
            let artifacts = tmp.path().join(format!(
                "artifacts-{name}-{}",
                value.replace(['/', '.'], "_")
            ));
            write_artifacts(&artifacts, &[(name, value)]);
            let err =
                build_kernel_package(&XpkgConfig::default(), &artifacts, &out, 1).unwrap_err();
            assert!(
                matches!(err, XpkgError::Kavrion(_)),
                "{name}={value:?} returned {err}"
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn rejects_symlinked_artifact() {
        let tmp = tempfile::tempdir().unwrap();
        let artifacts = tmp.path().join("artifacts");
        write_artifacts(&artifacts, &[]);
        fs::remove_file(artifacts.join("kernel.efi")).unwrap();
        std::os::unix::fs::symlink("initramfs.cpio", artifacts.join("kernel.efi")).unwrap();

        let err = build_kernel_package(
            &XpkgConfig::default(),
            &artifacts,
            &tmp.path().join("out"),
            1,
        )
        .unwrap_err();
        assert!(format!("{err}").contains("regular file"), "{err}");
    }
}
