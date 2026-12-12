//! Parse module metadata and build `kavrion-module-<name>` packages.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use crate::archive::create_package;
use crate::config::XpkgConfig;
use crate::error::{XpkgError, XpkgResult};
use crate::kavrion::types::{
    BuiltKavrionPackage, KavrionKind, ModuleMetadata, DEFAULT_ARCH, MAX_KMOD_SIZE,
    MAX_MODULE_METADATA_SIZE, MODULE_DIR, MODULE_PACKAGE_PREFIX,
};
use crate::kavrion::validate::{
    parse_module_dependency, validate_kernel_release, validate_name, validate_text,
    validate_version,
};
use crate::metadata::BuildProvenance;
use crate::recipe::{BuildSection, DependencySection, PackageSection, Recipe, SourceSection};

impl ModuleMetadata {
    /// Load and validate a module TOML metadata file.
    pub fn load(path: &Path) -> XpkgResult<Self> {
        let meta = fs::symlink_metadata(path).map_err(|e| {
            XpkgError::Kavrion(format!(
                "failed to read module metadata '{}': {e}",
                path.display()
            ))
        })?;

        if !meta.file_type().is_file() {
            return Err(XpkgError::Kavrion(format!(
                "module metadata '{}' must be a regular file",
                path.display()
            )));
        }
        if meta.len() > MAX_MODULE_METADATA_SIZE {
            return Err(XpkgError::Kavrion(format!(
                "module metadata '{}' is larger than {MAX_MODULE_METADATA_SIZE} bytes",
                path.display()
            )));
        }

        let content = fs::read_to_string(path).map_err(|e| {
            XpkgError::Kavrion(format!(
                "failed to read module metadata '{}': {e}",
                path.display()
            ))
        })?;

        let metadata: Self = toml::from_str(&content).map_err(|e| {
            XpkgError::Kavrion(format!("invalid module metadata '{}': {e}", path.display()))
        })?;

        metadata.validate()?;
        Ok(metadata)
    }

    /// Validate the metadata against schema 1.
    pub fn validate(&self) -> XpkgResult<()> {
        if self.schema != 1 {
            return Err(XpkgError::Kavrion(format!(
                "unsupported module metadata schema {}; only schema 1 is accepted",
                self.schema
            )));
        }

        validate_name(&self.name, "module name")?;
        validate_version(&self.version, "module version")?;

        if self.release == 0 {
            return Err(XpkgError::Kavrion(
                "module release must be an integer >= 1".into(),
            ));
        }

        validate_text(&self.description, "module description", 512)?;
        validate_text(&self.license, "module license", 128)?;
        validate_kernel_release(&self.kernel)?;

        if self.abi_major == 0 {
            return Err(XpkgError::Kavrion("module abi_major must be >= 1".into()));
        }

        let mut seen = BTreeSet::new();
        for raw in &self.depends {
            let dependency = parse_module_dependency(raw)?;
            if dependency.name == self.name {
                return Err(XpkgError::Kavrion(format!(
                    "module '{}' cannot depend on itself",
                    self.name
                )));
            }
            if !seen.insert(dependency.name.clone()) {
                return Err(XpkgError::Kavrion(format!(
                    "duplicate module dependency '{}'",
                    dependency.name
                )));
            }
        }

        for parameter in &self.params {
            validate_text(parameter, "module parameter", 512)?;
        }

        Ok(())
    }
}

/// Build a `.xp` package named `kavrion-module-<name>`.
///
/// The `.kmod` and its `.toml` metadata are installed under
/// `usr/lib/kavrion/modules/<kernel-release>/`. The package depends on the
/// exact kernel release and provides `kavrion-module(<name>=<version>)`.
pub fn build_module_package(
    config: &XpkgConfig,
    kmod: &Path,
    metadata_path: &Path,
    outdir: &Path,
) -> XpkgResult<BuiltKavrionPackage> {
    let metadata = ModuleMetadata::load(metadata_path)?;
    validate_companion_path(metadata_path, "toml", &metadata.name, "module metadata")?;
    validate_kmod(kmod, &metadata.name)?;

    let recipe = module_recipe(&metadata)?;

    let temp = tempfile::tempdir()?;
    let pkgdir = temp.path().join("pkg");
    let module_dir = pkgdir.join(MODULE_DIR).join(&metadata.kernel);
    fs::create_dir_all(&module_dir).map_err(|e| {
        XpkgError::Kavrion(format!(
            "failed to create staging directory '{}': {e}",
            module_dir.display()
        ))
    })?;

    copy_artifact(kmod, &module_dir.join(format!("{}.kmod", metadata.name)))?;
    copy_artifact(
        metadata_path,
        &module_dir.join(format!("{}.toml", metadata.name)),
    )?;

    let output = create_package(
        config,
        &recipe,
        &pkgdir,
        outdir,
        &BuildProvenance::default(),
    )?;

    Ok(BuiltKavrionPackage {
        kind: KavrionKind::Module,
        package_name: format!("{MODULE_PACKAGE_PREFIX}{}", metadata.name),
        version: metadata.version.clone(),
        release: metadata.release,
        layout: format!("{MODULE_DIR}/{}", metadata.kernel),
        output,
    })
}

fn module_recipe(metadata: &ModuleMetadata) -> XpkgResult<Recipe> {
    let mut depends = vec![format!("kavrion-kernel={}", metadata.kernel)];
    for raw in &metadata.depends {
        depends.push(parse_module_dependency(raw)?.package_dependency);
    }

    Ok(Recipe {
        package: PackageSection {
            name: format!("{MODULE_PACKAGE_PREFIX}{}", metadata.name),
            version: metadata.version.clone(),
            release: metadata.release,
            description: metadata.description.clone(),
            url: None,
            license: vec![metadata.license.clone()],
            arch: vec![DEFAULT_ARCH.to_string()],
            provides: vec![format!(
                "kavrion-module({}={})",
                metadata.name, metadata.version
            )],
            conflicts: Vec::new(),
            replaces: Vec::new(),
            backup: Vec::new(),
        },
        dependencies: DependencySection {
            depends,
            ..DependencySection::default()
        },
        source: SourceSection::default(),
        build: BuildSection::default(),
    })
}

// ── Artifact helpers ────────────────────────────────────────────────────────

fn validate_kmod(path: &Path, expected_name: &str) -> XpkgResult<()> {
    validate_companion_path(path, "kmod", expected_name, "module artifact")?;

    let meta = fs::symlink_metadata(path).map_err(|e| {
        XpkgError::Kavrion(format!(
            "failed to read module artifact '{}': {e}",
            path.display()
        ))
    })?;

    if !meta.file_type().is_file() {
        return Err(XpkgError::Kavrion(format!(
            "module artifact '{}' must be a regular file",
            path.display()
        )));
    }
    if meta.len() == 0 {
        return Err(XpkgError::Kavrion(format!(
            "module artifact '{}' is empty",
            path.display()
        )));
    }
    if meta.len() > MAX_KMOD_SIZE {
        return Err(XpkgError::Kavrion(format!(
            "module artifact '{}' is larger than the {MAX_KMOD_SIZE}-byte KMA limit",
            path.display()
        )));
    }

    Ok(())
}

fn validate_companion_path(
    path: &Path,
    expected_extension: &str,
    expected_stem: &str,
    what: &str,
) -> XpkgResult<()> {
    let extension = path.extension().and_then(|value| value.to_str());
    if extension != Some(expected_extension) {
        return Err(XpkgError::Kavrion(format!(
            "{what} '{}' must use the '.{expected_extension}' extension",
            path.display()
        )));
    }

    let stem = path.file_stem().and_then(|value| value.to_str());
    if stem != Some(expected_stem) {
        return Err(XpkgError::Kavrion(format!(
            "{what} '{}' must be named '{expected_stem}.{expected_extension}' to match \
             the metadata name",
            path.display()
        )));
    }

    Ok(())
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
    use std::path::PathBuf;

    fn metadata_toml(name: &str) -> String {
        format!(
            r#"schema = 1
name = "{name}"
version = "0.1.0"
release = 3
description = "Synthetic KMA module"
license = "GPL-3.0-or-later"
kernel = "2.0.0-kavrion"
abi_major = 1
abi_minor = 2
depends = ["helper>=0.2.0"]
params = ["debug=0"]
"#
        )
    }

    struct ModuleFixture {
        _tmp: tempfile::TempDir,
        kmod: PathBuf,
        meta: PathBuf,
        out: PathBuf,
    }

    impl ModuleFixture {
        fn new(name: &str) -> Self {
            let tmp = tempfile::tempdir().unwrap();
            let kmod = tmp.path().join(format!("{name}.kmod"));
            let meta = tmp.path().join(format!("{name}.toml"));
            fs::write(&kmod, b"synthetic kmod payload").unwrap();
            fs::write(&meta, metadata_toml(name)).unwrap();
            let out = tmp.path().join("out");
            Self {
                _tmp: tmp,
                kmod,
                meta,
                out,
            }
        }
    }

    #[test]
    fn builds_module_with_layout_and_relations() {
        let fixture = ModuleFixture::new("virtio-net");
        let built = build_module_package(
            &XpkgConfig::default(),
            &fixture.kmod,
            &fixture.meta,
            &fixture.out,
        )
        .unwrap();

        assert_eq!(built.kind, KavrionKind::Module);
        assert_eq!(built.package_name, "kavrion-module-virtio-net");
        assert_eq!(
            built.output.filename,
            "kavrion-module-virtio-net-0.1.0-3-x86_64.xp"
        );
        assert_eq!(built.layout, "usr/lib/kavrion/modules/2.0.0-kavrion");

        let pkginfo = read_pkginfo(&built.output.archive_path).unwrap();
        assert!(
            pkginfo.contains("pkgname = kavrion-module-virtio-net\n"),
            "{pkginfo}"
        );
        assert!(
            pkginfo.contains("provides = kavrion-module(virtio-net=0.1.0)\n"),
            "{pkginfo}"
        );
        assert!(
            pkginfo.contains("depend = kavrion-kernel=2.0.0-kavrion\n"),
            "{pkginfo}"
        );
        assert!(
            pkginfo.contains("depend = kavrion-module-helper>=0.2.0\n"),
            "{pkginfo}"
        );

        let files = list_package_files(&built.output.archive_path).unwrap();
        for required in [
            "usr/lib/kavrion/modules/2.0.0-kavrion/virtio-net.kmod",
            "usr/lib/kavrion/modules/2.0.0-kavrion/virtio-net.toml",
        ] {
            assert!(files.iter().any(|f| f == required), "missing {required}");
        }

        match inspect_package(&built.output.archive_path).unwrap() {
            KavrionInspection::Module(info) => {
                assert_eq!(info.name, "virtio-net");
                assert_eq!(info.version, "0.1.0");
                assert_eq!(info.release, "3");
                assert_eq!(info.kernel, "2.0.0-kavrion");
                assert_eq!(info.abi_major, 1);
                assert_eq!(info.abi_minor, 2);
                assert_eq!(info.module_depends, vec!["helper>=0.2.0"]);
                assert_eq!(info.parameters, vec!["debug=0"]);
                assert_eq!(info.artifacts.len(), 2);
            }
            KavrionInspection::Kernel(_) => panic!("expected module inspection"),
        }
    }

    #[test]
    fn schema_defaults_are_accepted() {
        let tmp = tempfile::tempdir().unwrap();
        let meta = tmp.path().join("minimal.toml");
        fs::write(
            &meta,
            r#"name = "minimal"
version = "1.0"
description = "Minimal module"
license = "MIT"
kernel = "1.0.0-kavrion"
abi_major = 1
abi_minor = 0
"#,
        )
        .unwrap();

        let metadata = ModuleMetadata::load(&meta).unwrap();
        assert_eq!(metadata.schema, 1);
        assert_eq!(metadata.release, 1);
        assert!(metadata.depends.is_empty());
        assert!(metadata.params.is_empty());
    }

    #[test]
    fn rejects_name_mismatch() {
        let fixture = ModuleFixture::new("virtio-net");
        let wrong = fixture._tmp.path().join("other.kmod");
        fs::write(&wrong, b"payload").unwrap();

        let err = build_module_package(&XpkgConfig::default(), &wrong, &fixture.meta, &fixture.out)
            .unwrap_err();
        assert!(format!("{err}").contains("must be named"), "{err}");
    }

    #[test]
    fn rejects_metadata_filename_mismatch() {
        let fixture = ModuleFixture::new("virtio-net");
        let wrong = fixture._tmp.path().join("metadata.toml");
        fs::write(&wrong, metadata_toml("virtio-net")).unwrap();

        let err = build_module_package(&XpkgConfig::default(), &fixture.kmod, &wrong, &fixture.out)
            .unwrap_err();
        assert!(format!("{err}").contains("must be named"), "{err}");
    }

    #[test]
    fn rejects_empty_and_oversized_kmod() {
        let fixture = ModuleFixture::new("virtio-net");
        fs::write(&fixture.kmod, b"").unwrap();
        let err = build_module_package(
            &XpkgConfig::default(),
            &fixture.kmod,
            &fixture.meta,
            &fixture.out,
        )
        .unwrap_err();
        assert!(format!("{err}").contains("is empty"), "{err}");

        let file = fs::File::create(&fixture.kmod).unwrap();
        file.set_len(MAX_KMOD_SIZE + 1).unwrap();
        let err = build_module_package(
            &XpkgConfig::default(),
            &fixture.kmod,
            &fixture.meta,
            &fixture.out,
        )
        .unwrap_err();
        assert!(format!("{err}").contains("KMA limit"), "{err}");
    }

    #[test]
    fn rejects_invalid_metadata() {
        let tmp = tempfile::tempdir().unwrap();
        let kmod = tmp.path().join("demo.kmod");
        fs::write(&kmod, b"payload").unwrap();

        let valid = metadata_toml("demo");
        let cases = [
            ("schema = 1", "schema = 2"),
            ("name = \"demo\"", "name = \"Demo\""),
            ("version = \"0.1.0\"", "version = \"0.1.0-rc1\""),
            ("release = 3", "release = 0"),
            ("kernel = \"2.0.0-kavrion\"", "kernel = \"2.0.0\""),
            ("abi_major = 1", "abi_major = 0"),
            ("depends = [\"helper>=0.2.0\"]", "depends = [\"demo\"]"),
            ("depends = [\"helper>=0.2.0\"]", "depends = [\"a\", \"a\"]"),
            ("params = [\"debug=0\"]", "params = [\"two\\nlines\"]"),
            (
                "description = \"Synthetic KMA module\"",
                "description = \"\"",
            ),
            ("license = \"GPL-3.0-or-later\"", "license = \"\""),
        ];

        for (from, to) in cases {
            let content = valid.replace(from, to);
            assert_ne!(content, valid, "replacement did not apply: {from}");
            let meta = tmp.path().join("demo.toml");
            fs::write(&meta, content).unwrap();
            let err = build_module_package(
                &XpkgConfig::default(),
                &kmod,
                &meta,
                &tmp.path().join("out"),
            )
            .unwrap_err();
            assert!(
                matches!(err, XpkgError::Kavrion(_)),
                "{from} -> {to}: {err}"
            );
        }
    }

    #[test]
    fn rejects_unknown_metadata_field() {
        let tmp = tempfile::tempdir().unwrap();
        let meta = tmp.path().join("demo.toml");
        fs::write(
            &meta,
            format!("{}\nunknown_field = true\n", metadata_toml("demo")),
        )
        .unwrap();

        let err = ModuleMetadata::load(&meta).unwrap_err();
        assert!(format!("{err}").contains("unknown field"), "{err}");
    }
}
