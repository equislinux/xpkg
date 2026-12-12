//! Validate and inspect Kavrion kernel and module packages.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::Read;
use std::path::{Component, Path};

use crate::archive::decoded_reader;
use crate::error::{XpkgError, XpkgResult};
use crate::kavrion::types::{
    KavrionArtifact, KavrionInspection, KernelInspection, ModuleAbi, ModuleInspection,
    ModuleMetadata, KERNEL_CONFLICTS, KERNEL_DIR, KERNEL_PACKAGE, KERNEL_RELEASE_SUFFIX,
    MAX_KMOD_SIZE, MAX_MODULE_METADATA_SIZE, MODULE_DIR, MODULE_PACKAGE_PREFIX,
};
use crate::kavrion::validate::{
    parse_module_dependency, validate_arch, validate_kernel_release, validate_name,
    validate_version,
};

const MAX_INSPECT_METADATA: u64 = 1024 * 1024;
const MAX_KERNEL_METADATA: u64 = 4096;

const KERNEL_FILES: &[&str] = &[
    "kernel.efi",
    "initramfs.cpio",
    "version",
    "abi",
    "arch",
    "module-abi",
    "pkgbase",
];

/// A regular file read from the package archive.
#[derive(Debug)]
struct ArchiveFile {
    path: String,
    size: u64,
    data: Option<Vec<u8>>,
}

/// Files inside a single `<prefix>/<directory>/` tree.
struct DirectoryContents<'a> {
    name: String,
    files: BTreeMap<String, &'a ArchiveFile>,
}

/// Inspect a `.xp` package and validate the Kavrion layout and relations.
pub fn inspect_package(path: &Path) -> XpkgResult<KavrionInspection> {
    let files = scan_package(path)?;
    let package = path
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| path.display().to_string());

    let pkginfo_file = files
        .iter()
        .find(|file| file.path == ".PKGINFO")
        .ok_or_else(|| XpkgError::Kavrion("package does not contain .PKGINFO".into()))?;
    let pkginfo_data = pkginfo_file.data.as_deref().ok_or_else(|| {
        XpkgError::Kavrion(".PKGINFO must be a regular file inside the archive".into())
    })?;
    let info = parse_pkginfo(pkginfo_data)?;

    if info.name == KERNEL_PACKAGE {
        if files
            .iter()
            .any(|file| file.path.starts_with(&format!("{MODULE_DIR}/")))
        {
            return Err(XpkgError::Kavrion(
                "kavrion-kernel package must not contain module directories".into(),
            ));
        }
        let inspection = inspect_kernel(&files, info, package)?;
        return Ok(KavrionInspection::Kernel(inspection));
    }

    if let Some(module_name) = info.name.strip_prefix(MODULE_PACKAGE_PREFIX) {
        if module_name.is_empty() {
            return Err(XpkgError::Kavrion(
                "module package name has an empty module name".into(),
            ));
        }
        validate_name(module_name, "module package name")?;
        if files
            .iter()
            .any(|file| file.path.starts_with(&format!("{KERNEL_DIR}/")))
        {
            return Err(XpkgError::Kavrion(
                "module package must not contain kernel directories".into(),
            ));
        }
        let inspection = inspect_module(&files, info, package)?;
        return Ok(KavrionInspection::Module(inspection));
    }

    Err(XpkgError::Kavrion(format!(
        "'{}' is not a Kavrion package (expected '{}' or '{}<name>')",
        info.name, KERNEL_PACKAGE, MODULE_PACKAGE_PREFIX
    )))
}

// ── Kernel inspection ───────────────────────────────────────────────────────

fn inspect_kernel(
    files: &[ArchiveFile],
    info: PkgInfo,
    package: String,
) -> XpkgResult<KernelInspection> {
    let prefix = format!("{KERNEL_DIR}/");
    let contents = collect_single_directory(files, &prefix, "kernel package")?;
    let kernel_release = contents.name.clone();
    validate_kernel_release(&kernel_release)?;

    let unexpected: Vec<&str> = contents
        .files
        .keys()
        .map(String::as_str)
        .filter(|name| !KERNEL_FILES.contains(name))
        .collect();
    if !unexpected.is_empty() {
        return Err(XpkgError::Kavrion(format!(
            "unexpected file(s) in '{}': {}",
            prefix,
            unexpected.join(", ")
        )));
    }

    required_entry(&contents, "kernel.efi", "kernel payload")?;
    required_entry(&contents, "initramfs.cpio", "initramfs")?;
    let version = read_text_entry(
        required_entry(&contents, "version", "kernel version")?,
        "kernel version metadata",
        MAX_KERNEL_METADATA,
    )?;
    let abi_text = read_text_entry(
        required_entry(&contents, "abi", "kernel ABI")?,
        "kernel ABI metadata",
        MAX_KERNEL_METADATA,
    )?;
    let arch = read_text_entry(
        required_entry(&contents, "arch", "kernel architecture")?,
        "kernel architecture metadata",
        MAX_KERNEL_METADATA,
    )?;
    let module_abi_text = read_text_entry(
        required_entry(&contents, "module-abi", "module ABI")?,
        "module ABI metadata",
        MAX_KERNEL_METADATA,
    )?;
    let pkgbase = read_text_entry(
        required_entry(&contents, "pkgbase", "pkgbase")?,
        "pkgbase metadata",
        MAX_KERNEL_METADATA,
    )?;

    validate_version(&version, "kernel version")?;
    validate_arch(&arch)?;
    validate_name(&pkgbase, "pkgbase")?;

    let bare_release = kernel_release
        .strip_suffix(KERNEL_RELEASE_SUFFIX)
        .unwrap_or_default();
    if version != bare_release {
        return Err(XpkgError::Kavrion(format!(
            "kernel metadata version '{version}' does not match directory \
             '{kernel_release}'"
        )));
    }
    if info.version != version {
        return Err(XpkgError::Kavrion(format!(
            ".PKGINFO version '{}' does not match kernel version '{version}'",
            info.version
        )));
    }
    if info.arch != arch {
        return Err(XpkgError::Kavrion(format!(
            ".PKGINFO architecture '{}' does not match kernel metadata '{arch}'",
            info.arch
        )));
    }

    let abi: u32 = abi_text.parse().map_err(|_| {
        XpkgError::Kavrion(format!(
            "invalid kernel ABI '{abi_text}': expected an integer"
        ))
    })?;
    if abi == 0 {
        return Err(XpkgError::Kavrion(
            "kernel ABI must be an integer >= 1".into(),
        ));
    }
    let module_abi = ModuleAbi::parse(&module_abi_text)?;

    require_provide(&info, "linux")?;
    require_provide(&info, &format!("kavrion-kernel-abi={abi}"))?;
    require_provide(&info, &format!("kavrion-kernel={kernel_release}"))?;

    for conflict in KERNEL_CONFLICTS {
        require_relation(&info.conflicts, conflict, "conflict")?;
        require_relation(&info.replaces, conflict, "replaces")?;
    }

    let mut artifacts: Vec<KavrionArtifact> = contents
        .files
        .iter()
        .map(|(name, file)| KavrionArtifact {
            path: format!("{prefix}{kernel_release}/{name}"),
            size: file.size,
        })
        .collect();
    artifacts.sort_by(|a, b| a.path.cmp(&b.path));

    Ok(KernelInspection {
        package,
        name: info.name,
        version,
        release: info.release,
        arch,
        description: info.description,
        license: info.license.join(", "),
        kernel_release,
        kernel_abi: abi,
        module_abi,
        pkgbase,
        provides: info.provides,
        depends: info.depends,
        conflicts: info.conflicts,
        replaces: info.replaces,
        artifacts,
    })
}

// ── Module inspection ───────────────────────────────────────────────────────

fn inspect_module(
    files: &[ArchiveFile],
    info: PkgInfo,
    package: String,
) -> XpkgResult<ModuleInspection> {
    let name = info
        .name
        .strip_prefix(MODULE_PACKAGE_PREFIX)
        .unwrap_or_default()
        .to_string();

    let prefix = format!("{MODULE_DIR}/");
    let contents = collect_single_directory(files, &prefix, "module package")?;
    let kernel = contents.name.clone();
    validate_kernel_release(&kernel)?;

    let kmod_name = format!("{name}.kmod");
    let meta_name = format!("{name}.toml");
    let allowed = [kmod_name.as_str(), meta_name.as_str()];
    let unexpected: Vec<&str> = contents
        .files
        .keys()
        .map(String::as_str)
        .filter(|entry| !allowed.contains(entry))
        .collect();
    if !unexpected.is_empty() {
        return Err(XpkgError::Kavrion(format!(
            "unexpected file(s) in '{}': {}",
            prefix,
            unexpected.join(", ")
        )));
    }

    let kmod = required_entry(&contents, &kmod_name, "module artifact")?;
    if kmod.size > MAX_KMOD_SIZE {
        return Err(XpkgError::Kavrion(format!(
            "module artifact '{}' is larger than the {MAX_KMOD_SIZE}-byte KMA limit",
            kmod.path
        )));
    }
    let meta = required_entry(&contents, &meta_name, "module metadata")?;
    if meta.size > MAX_MODULE_METADATA_SIZE {
        return Err(XpkgError::Kavrion(format!(
            "module metadata '{}' is larger than {MAX_MODULE_METADATA_SIZE} bytes",
            meta.path
        )));
    }

    let metadata = parse_module_metadata(meta)?;
    if metadata.name != name {
        return Err(XpkgError::Kavrion(format!(
            "module metadata name '{}' does not match package name '{name}'",
            metadata.name
        )));
    }
    if metadata.version != info.version {
        return Err(XpkgError::Kavrion(format!(
            "module metadata version '{}' does not match .PKGINFO version '{}'",
            metadata.version, info.version
        )));
    }
    if metadata.release.to_string() != info.release {
        return Err(XpkgError::Kavrion(format!(
            "module metadata release '{}' does not match .PKGINFO release '{}'",
            metadata.release, info.release
        )));
    }
    if metadata.kernel != kernel {
        return Err(XpkgError::Kavrion(format!(
            "module metadata kernel '{}' does not match directory '{kernel}'",
            metadata.kernel
        )));
    }
    if metadata.description != info.description {
        return Err(XpkgError::Kavrion(format!(
            "module metadata description '{}' does not match .PKGINFO description '{}'",
            metadata.description, info.description
        )));
    }
    if !info
        .license
        .iter()
        .any(|license| license == &metadata.license)
    {
        return Err(XpkgError::Kavrion(format!(
            "module metadata license '{}' is not present in .PKGINFO",
            metadata.license
        )));
    }
    validate_arch(&info.arch)?;

    require_provide(
        &info,
        &format!("kavrion-module({}={})", metadata.name, metadata.version),
    )?;
    require_relation(&info.depends, &format!("kavrion-kernel={kernel}"), "depend")?;

    for raw in &metadata.depends {
        let dependency = parse_module_dependency(raw)?;
        require_relation(&info.depends, &dependency.package_dependency, "depend")?;
    }

    let mut artifacts: Vec<KavrionArtifact> = [(kmod_name, kmod.size), (meta_name, meta.size)]
        .into_iter()
        .map(|(file_name, size)| KavrionArtifact {
            path: format!("{prefix}{kernel}/{file_name}"),
            size,
        })
        .collect();
    artifacts.sort_by(|a, b| a.path.cmp(&b.path));

    Ok(ModuleInspection {
        package,
        name,
        version: info.version,
        release: info.release,
        arch: info.arch,
        description: info.description,
        license: info.license.join(", "),
        kernel,
        abi_major: metadata.abi_major,
        abi_minor: metadata.abi_minor,
        module_depends: metadata.depends,
        parameters: metadata.params,
        provides: info.provides,
        depends: info.depends,
        conflicts: info.conflicts,
        replaces: info.replaces,
        artifacts,
    })
}

// ── Archive scan ────────────────────────────────────────────────────────────

fn scan_package(path: &Path) -> XpkgResult<Vec<ArchiveFile>> {
    let file = File::open(path).map_err(|e| {
        XpkgError::Kavrion(format!("failed to open package '{}': {e}", path.display()))
    })?;
    let decoder = decoded_reader(file)?;
    let mut archive = tar::Archive::new(decoder);
    let mut files = Vec::new();
    let mut seen = BTreeSet::new();

    for entry in archive
        .entries()
        .map_err(|e| XpkgError::Archive(format!("tar entries: {e}")))?
    {
        let mut entry = entry.map_err(|e| XpkgError::Archive(format!("tar entry: {e}")))?;
        let raw_path = entry
            .path()
            .map_err(|e| XpkgError::Archive(format!("tar path: {e}")))?
            .into_owned();
        let Some(archive_path) = normalize_archive_path(&raw_path)? else {
            continue;
        };

        if !entry.header().entry_type().is_file() {
            continue;
        }
        if !seen.insert(archive_path.clone()) {
            return Err(XpkgError::Kavrion(format!(
                "duplicate archive entry '{archive_path}'"
            )));
        }

        let size = entry
            .header()
            .size()
            .map_err(|e| XpkgError::Archive(format!("tar size for '{archive_path}': {e}")))?;
        let data = if wants_metadata_content(&archive_path) {
            if size > MAX_INSPECT_METADATA {
                return Err(XpkgError::Kavrion(format!(
                    "metadata file '{archive_path}' is larger than {MAX_INSPECT_METADATA} bytes"
                )));
            }
            let mut buffer = Vec::with_capacity(size as usize);
            entry
                .read_to_end(&mut buffer)
                .map_err(|e| XpkgError::Archive(format!("read '{archive_path}': {e}")))?;
            Some(buffer)
        } else {
            None
        };

        files.push(ArchiveFile {
            path: archive_path,
            size,
            data,
        });
    }

    Ok(files)
}

fn normalize_archive_path(raw: &Path) -> XpkgResult<Option<String>> {
    if raw.is_absolute() {
        return Err(XpkgError::Kavrion(format!(
            "archive path '{}' must be relative",
            raw.display()
        )));
    }

    let mut parts = Vec::new();
    for component in raw.components() {
        match component {
            Component::Normal(part) => {
                let part = part.to_str().ok_or_else(|| {
                    XpkgError::Kavrion(format!(
                        "archive path '{}' is not valid UTF-8",
                        raw.display()
                    ))
                })?;
                parts.push(part.to_string());
            }
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(XpkgError::Kavrion(format!(
                    "archive path '{}' contains an unsafe component",
                    raw.display()
                )));
            }
        }
    }

    if parts.is_empty() {
        return Ok(None);
    }
    Ok(Some(parts.join("/")))
}

fn wants_metadata_content(path: &str) -> bool {
    if path == ".PKGINFO" {
        return true;
    }

    if let Some(rest) = path
        .strip_prefix(KERNEL_DIR)
        .and_then(|r| r.strip_prefix('/'))
    {
        if let Some((_directory, name)) = rest.split_once('/') {
            return matches!(name, "version" | "abi" | "arch" | "module-abi" | "pkgbase");
        }
    }

    if let Some(rest) = path
        .strip_prefix(MODULE_DIR)
        .and_then(|r| r.strip_prefix('/'))
    {
        if let Some((_directory, name)) = rest.split_once('/') {
            return name.ends_with(".toml");
        }
    }

    false
}

fn collect_single_directory<'a>(
    files: &'a [ArchiveFile],
    prefix: &str,
    what: &str,
) -> XpkgResult<DirectoryContents<'a>> {
    let mut directories = BTreeSet::new();
    let mut entries = Vec::new();

    for file in files {
        let Some(rest) = file.path.strip_prefix(prefix) else {
            continue;
        };
        let mut parts = rest.split('/');
        let directory = parts.next().unwrap_or_default();
        if directory.is_empty() {
            return Err(XpkgError::Kavrion(format!(
                "{what} contains an invalid path '{}'",
                file.path
            )));
        }
        let name = match (parts.next(), parts.next()) {
            (Some(name), None) => name,
            (Some(_), Some(_)) => {
                return Err(XpkgError::Kavrion(format!(
                    "{what} contains an unexpected subdirectory in '{}'",
                    file.path
                )));
            }
            (None, _) => {
                return Err(XpkgError::Kavrion(format!(
                    "{what} contains a file outside a package directory: '{}'",
                    file.path
                )));
            }
        };
        directories.insert(directory.to_string());
        entries.push((directory.to_string(), name.to_string(), file));
    }

    if directories.is_empty() {
        return Err(XpkgError::Kavrion(format!(
            "{what} does not contain the expected directory '{prefix}<name>/'"
        )));
    }
    if directories.len() > 1 {
        return Err(XpkgError::Kavrion(format!(
            "{what} contains multiple directories: {}",
            directories.into_iter().collect::<Vec<_>>().join(", ")
        )));
    }

    let directory = directories.into_iter().next().unwrap_or_default();
    let mut contents = BTreeMap::new();
    for (entry_directory, name, file) in entries {
        if entry_directory != directory {
            return Err(XpkgError::Kavrion(format!(
                "{what} contains multiple directories"
            )));
        }
        contents.insert(name, file);
    }

    Ok(DirectoryContents {
        name: directory,
        files: contents,
    })
}

fn required_entry<'a>(
    contents: &'a DirectoryContents<'a>,
    name: &str,
    label: &str,
) -> XpkgResult<&'a ArchiveFile> {
    let file = contents.files.get(name).copied().ok_or_else(|| {
        XpkgError::Kavrion(format!("missing {label} '{}/{}'", contents.name, name))
    })?;
    if file.size == 0 {
        return Err(XpkgError::Kavrion(format!(
            "{label} '{}/{}' is empty",
            contents.name, name
        )));
    }
    Ok(file)
}

fn read_text_entry(file: &ArchiveFile, label: &str, max_size: u64) -> XpkgResult<String> {
    if file.size > max_size {
        return Err(XpkgError::Kavrion(format!(
            "{label} '{}' is larger than {max_size} bytes",
            file.path
        )));
    }
    let data = file.data.as_deref().ok_or_else(|| {
        XpkgError::Kavrion(format!(
            "{label} '{}' was not read from the archive",
            file.path
        ))
    })?;
    let text = std::str::from_utf8(data).map_err(|e| {
        XpkgError::Kavrion(format!("{label} '{}' is not valid UTF-8: {e}", file.path))
    })?;
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err(XpkgError::Kavrion(format!(
            "{label} '{}' is empty",
            file.path
        )));
    }
    if trimmed.contains('\n') || trimmed.contains('\r') {
        return Err(XpkgError::Kavrion(format!(
            "{label} '{}' must contain a single line",
            file.path
        )));
    }
    Ok(trimmed.to_string())
}

fn parse_module_metadata(file: &ArchiveFile) -> XpkgResult<ModuleMetadata> {
    let data = file.data.as_deref().ok_or_else(|| {
        XpkgError::Kavrion(format!(
            "module metadata '{}' was not read from the archive",
            file.path
        ))
    })?;
    let text = std::str::from_utf8(data).map_err(|e| {
        XpkgError::Kavrion(format!(
            "module metadata '{}' is not valid UTF-8: {e}",
            file.path
        ))
    })?;
    let metadata: ModuleMetadata = toml::from_str(text)
        .map_err(|e| XpkgError::Kavrion(format!("invalid module metadata '{}': {e}", file.path)))?;
    metadata.validate()?;
    Ok(metadata)
}

// ── .PKGINFO parsing ────────────────────────────────────────────────────────

struct PkgInfo {
    name: String,
    version: String,
    release: String,
    description: String,
    arch: String,
    license: Vec<String>,
    provides: Vec<String>,
    depends: Vec<String>,
    conflicts: Vec<String>,
    replaces: Vec<String>,
}

fn parse_pkginfo(data: &[u8]) -> XpkgResult<PkgInfo> {
    let text = std::str::from_utf8(data)
        .map_err(|e| XpkgError::Kavrion(format!(".PKGINFO is not valid UTF-8: {e}")))?;

    let mut fields: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some((key, value)) = line.split_once('=') {
            fields
                .entry(key.trim().to_string())
                .or_default()
                .push(value.trim().to_string());
        }
    }

    let name = first_field(&fields, "pkgname");
    if name.is_empty() {
        return Err(XpkgError::Kavrion(
            ".PKGINFO is missing required field 'pkgname'".into(),
        ));
    }

    let raw_version = first_field(&fields, "pkgver");
    if raw_version.is_empty() {
        return Err(XpkgError::Kavrion(
            ".PKGINFO is missing required field 'pkgver'".into(),
        ));
    }
    let (version, release) = split_version(&raw_version, &first_field(&fields, "pkgrel"));
    if version.is_empty() || release.is_empty() {
        return Err(XpkgError::Kavrion(format!(
            ".PKGINFO has an invalid pkgver '{raw_version}'"
        )));
    }

    Ok(PkgInfo {
        name,
        version,
        release,
        description: first_field(&fields, "pkgdesc"),
        arch: first_field(&fields, "arch"),
        license: all_fields(&fields, "license"),
        provides: all_fields(&fields, "provides"),
        depends: all_fields(&fields, "depend"),
        conflicts: all_fields(&fields, "conflict"),
        replaces: all_fields(&fields, "replaces"),
    })
}

fn first_field(fields: &BTreeMap<String, Vec<String>>, key: &str) -> String {
    fields
        .get(key)
        .and_then(|values| values.first())
        .cloned()
        .unwrap_or_default()
}

fn all_fields(fields: &BTreeMap<String, Vec<String>>, key: &str) -> Vec<String> {
    fields.get(key).cloned().unwrap_or_default()
}

fn split_version(raw: &str, pkgrel: &str) -> (String, String) {
    let mut version = raw.to_string();
    let mut release = pkgrel.to_string();

    if release.is_empty() {
        if let Some((left, right)) = raw.rsplit_once('-') {
            if !left.is_empty() && !right.is_empty() {
                version = left.to_string();
                release = right.to_string();
            }
        }
    } else {
        let suffix = format!("-{release}");
        if let Some(stripped) = version.strip_suffix(&suffix) {
            version = stripped.to_string();
        }
    }

    if release.is_empty() {
        release = "1".to_string();
    }

    (version, release)
}

// ── Relation helpers ────────────────────────────────────────────────────────

fn require_provide(info: &PkgInfo, expected: &str) -> XpkgResult<()> {
    if info.provides.iter().any(|provide| provide == expected) {
        return Ok(());
    }
    Err(XpkgError::Kavrion(format!(
        ".PKGINFO is missing 'provides = {expected}' (found: {})",
        info.provides.join(", ")
    )))
}

fn require_relation(relations: &[String], expected: &str, kind: &str) -> XpkgResult<()> {
    if relations.iter().any(|relation| relation == expected) {
        return Ok(());
    }
    Err(XpkgError::Kavrion(format!(
        ".PKGINFO is missing '{kind} = {expected}' (found: {})",
        relations.join(", ")
    )))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::archive::create_package;
    use crate::config::XpkgConfig;
    use crate::kavrion::kernel::build_kernel_package;
    use crate::kavrion::module::build_module_package;
    use crate::metadata::BuildProvenance;
    use crate::recipe::{DependencySection, PackageSection, Recipe, SourceSection};
    use std::fs;

    fn raw_package(path: &Path, pkginfo: &str, files: &[(&str, &[u8])]) {
        let mut builder = tar::Builder::new(Vec::new());
        let mut header = tar::Header::new_gnu();
        header.set_size(pkginfo.len() as u64);
        header.set_mode(0o644);
        header.set_cksum();
        builder
            .append_data(&mut header, ".PKGINFO", pkginfo.as_bytes())
            .unwrap();

        for (name, data) in files {
            let mut header = tar::Header::new_gnu();
            header.set_size(data.len() as u64);
            header.set_mode(0o644);
            header.set_cksum();
            builder.append_data(&mut header, name, *data).unwrap();
        }

        let tar_bytes = builder.into_inner().unwrap();
        let compressed = zstd::encode_all(tar_bytes.as_slice(), 3).unwrap();
        fs::write(path, compressed).unwrap();
    }

    fn normal_package(path: &Path) {
        let tmp = tempfile::tempdir().unwrap();
        let pkgdir = tmp.path().join("pkg");
        fs::create_dir_all(pkgdir.join("usr/bin")).unwrap();
        fs::write(pkgdir.join("usr/bin/hello"), b"hello").unwrap();
        let recipe = Recipe {
            package: PackageSection {
                name: "hello".into(),
                version: "1.0".into(),
                release: 1,
                description: "Hello".into(),
                url: None,
                license: vec!["MIT".into()],
                arch: vec!["x86_64".into()],
                provides: Vec::new(),
                conflicts: Vec::new(),
                replaces: Vec::new(),
                backup: Vec::new(),
            },
            dependencies: DependencySection::default(),
            source: SourceSection::default(),
            build: crate::recipe::BuildSection::default(),
        };
        create_package(
            &XpkgConfig::default(),
            &recipe,
            &pkgdir,
            tmp.path(),
            &BuildProvenance::default(),
        )
        .unwrap();
        let built = tmp.path().join("hello-1.0-1-x86_64.xp");
        fs::copy(&built, path).unwrap();
    }

    #[test]
    fn inspects_built_kernel_package() {
        let tmp = tempfile::tempdir().unwrap();
        let artifacts = tmp.path().join("artifacts");
        fs::create_dir_all(&artifacts).unwrap();
        fs::write(artifacts.join("kernel.efi"), b"kernel").unwrap();
        fs::write(artifacts.join("initramfs.cpio"), b"initramfs").unwrap();

        let built =
            build_kernel_package(&XpkgConfig::default(), &artifacts, tmp.path(), 2).unwrap();
        let inspection = inspect_package(&built.output.archive_path).unwrap();
        match inspection {
            KavrionInspection::Kernel(info) => {
                assert_eq!(info.name, "kavrion-kernel");
                assert_eq!(info.release, "2");
                assert_eq!(info.artifacts.len(), KERNEL_FILES.len());
            }
            KavrionInspection::Module(_) => panic!("expected kernel"),
        }
    }

    #[test]
    fn inspects_built_module_package() {
        let tmp = tempfile::tempdir().unwrap();
        let kmod = tmp.path().join("demo.kmod");
        let meta = tmp.path().join("demo.toml");
        fs::write(&kmod, b"kmod").unwrap();
        fs::write(
            &meta,
            r#"schema = 1
name = "demo"
version = "1.0.0"
release = 1
description = "Demo module"
license = "MIT"
kernel = "1.0.0-kavrion"
abi_major = 1
abi_minor = 0
"#,
        )
        .unwrap();

        let built = build_module_package(&XpkgConfig::default(), &kmod, &meta, tmp.path()).unwrap();
        let inspection = inspect_package(&built.output.archive_path).unwrap();
        match inspection {
            KavrionInspection::Module(info) => {
                assert_eq!(info.name, "demo");
                assert_eq!(info.kernel, "1.0.0-kavrion");
                assert_eq!(info.artifacts.len(), 2);
            }
            KavrionInspection::Kernel(_) => panic!("expected module"),
        }
    }

    #[test]
    fn rejects_non_kavrion_package() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("hello-1.0-1-x86_64.xp");
        normal_package(&path);

        let err = inspect_package(&path).unwrap_err();
        assert!(
            format!("{err}").contains("is not a Kavrion package"),
            "{err}"
        );
    }

    #[test]
    fn rejects_package_without_pkginfo() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("empty.xp");
        let tar_bytes = {
            let mut builder = tar::Builder::new(Vec::new());
            builder.finish().unwrap();
            builder.into_inner().unwrap()
        };
        fs::write(&path, zstd::encode_all(tar_bytes.as_slice(), 3).unwrap()).unwrap();

        let err = inspect_package(&path).unwrap_err();
        assert!(format!("{err}").contains(".PKGINFO"), "{err}");
    }

    #[test]
    fn rejects_unexpected_file_in_kernel_directory() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("kernel.xp");
        let pkginfo = "\
pkgname = kavrion-kernel\n\
pkgver = 1.0.0-1\n\
pkgdesc = Kernel\n\
arch = x86_64\n\
license = MIT\n\
provides = linux\n\
provides = kavrion-kernel-abi=1\n\
provides = kavrion-kernel=1.0.0-kavrion\n\
";
        raw_package(
            &path,
            pkginfo,
            &[
                ("usr/lib/kavrion/kernel/1.0.0-kavrion/kernel.efi", b"kernel"),
                ("usr/lib/kavrion/kernel/1.0.0-kavrion/extra.txt", b"extra"),
            ],
        );

        let err = inspect_package(&path).unwrap_err();
        assert!(format!("{err}").contains("unexpected file"), "{err}");
    }

    #[test]
    fn normalize_rejects_unsafe_paths() {
        assert!(normalize_archive_path(Path::new("../evil")).is_err());
        assert!(normalize_archive_path(Path::new("/etc/passwd")).is_err());
        assert_eq!(
            normalize_archive_path(Path::new("./usr/bin/x")).unwrap(),
            Some("usr/bin/x".to_string())
        );
        assert_eq!(
            normalize_archive_path(Path::new("usr/lib/kavrion/kernel/1.0.0-kavrion/abi")).unwrap(),
            Some("usr/lib/kavrion/kernel/1.0.0-kavrion/abi".to_string())
        );
    }
}
