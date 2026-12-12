//! Names, versions, and dependency validation for Kavrion packages.
//!
//! These checks are deliberately packaging-level: they keep paths and
//! `.PKGINFO` fields well formed without parsing the `.kmod` ELF payload.

use crate::error::{XpkgError, XpkgResult};
use crate::kavrion::types::KERNEL_RELEASE_SUFFIX;

/// Validate a package or module name.
///
/// Names are lowercase ASCII, start with an alphanumeric character and may
/// contain `@`, `.`, `_`, `+` and `-`.
pub fn validate_name(value: &str, what: &str) -> XpkgResult<()> {
    if value.is_empty() {
        return Err(XpkgError::Kavrion(format!("{what} must not be empty")));
    }
    if value.len() > 64 {
        return Err(XpkgError::Kavrion(format!(
            "{what} '{value}' is longer than 64 characters"
        )));
    }

    let mut chars = value.chars();
    let first = chars.next().unwrap_or_default();
    if !first.is_ascii_lowercase() && !first.is_ascii_digit() {
        return Err(XpkgError::Kavrion(format!(
            "{what} '{value}' must start with a lowercase letter or digit"
        )));
    }

    if let Some(bad) = value.chars().find(|c| {
        !c.is_ascii_lowercase() && !c.is_ascii_digit() && !matches!(c, '@' | '.' | '_' | '+' | '-')
    }) {
        return Err(XpkgError::Kavrion(format!(
            "{what} '{value}' contains invalid character '{bad}'"
        )));
    }

    Ok(())
}

/// Validate a package version.
///
/// Hyphens are rejected because `pkgver-pkgrel` uses `-` as its separator.
/// Epochs (`1:`), periods, underscores, plus signs and tildes are accepted.
pub fn validate_version(value: &str, what: &str) -> XpkgResult<()> {
    if value.is_empty() {
        return Err(XpkgError::Kavrion(format!("{what} must not be empty")));
    }
    if value.len() > 128 {
        return Err(XpkgError::Kavrion(format!(
            "{what} '{value}' is longer than 128 characters"
        )));
    }

    let mut chars = value.chars();
    let first = chars.next().unwrap_or_default();
    if !first.is_ascii_alphanumeric() {
        return Err(XpkgError::Kavrion(format!(
            "{what} '{value}' must start with an alphanumeric character"
        )));
    }

    if let Some(bad) = value
        .chars()
        .find(|c| !c.is_ascii_alphanumeric() && !matches!(c, '.' | '_' | '+' | ':' | '~'))
    {
        return Err(XpkgError::Kavrion(format!(
            "{what} '{value}' contains invalid character '{bad}' (hyphens are not allowed)"
        )));
    }

    Ok(())
}

/// Validate an architecture name.
pub fn validate_arch(value: &str) -> XpkgResult<()> {
    if value.is_empty() {
        return Err(XpkgError::Kavrion("architecture must not be empty".into()));
    }
    if value.len() > 32 {
        return Err(XpkgError::Kavrion(format!(
            "architecture '{value}' is longer than 32 characters"
        )));
    }

    let mut chars = value.chars();
    let first = chars.next().unwrap_or_default();
    if !first.is_ascii_alphanumeric() {
        return Err(XpkgError::Kavrion(format!(
            "architecture '{value}' must start with an alphanumeric character"
        )));
    }
    if let Some(bad) = value
        .chars()
        .find(|c| !c.is_ascii_lowercase() && !c.is_ascii_digit() && *c != '_')
    {
        return Err(XpkgError::Kavrion(format!(
            "architecture '{value}' contains invalid character '{bad}'"
        )));
    }

    Ok(())
}

/// Validate a kernel release (`<version>-kavrion`).
pub fn validate_kernel_release(value: &str) -> XpkgResult<()> {
    let bare = value.strip_suffix(KERNEL_RELEASE_SUFFIX).ok_or_else(|| {
        XpkgError::Kavrion(format!(
            "kernel release '{value}' must end with '{KERNEL_RELEASE_SUFFIX}'"
        ))
    })?;

    if bare.is_empty() {
        return Err(XpkgError::Kavrion(format!(
            "kernel release '{value}' has an empty version part"
        )));
    }

    validate_version(bare, "kernel version")
}

/// Validate a single-line text field (description, license, parameter).
pub fn validate_text(value: &str, what: &str, max_len: usize) -> XpkgResult<()> {
    if value.is_empty() {
        return Err(XpkgError::Kavrion(format!("{what} must not be empty")));
    }
    if value.len() > max_len {
        return Err(XpkgError::Kavrion(format!(
            "{what} is longer than {max_len} characters"
        )));
    }
    if value.trim() != value {
        return Err(XpkgError::Kavrion(format!(
            "{what} must not have leading or trailing whitespace"
        )));
    }
    if let Some(bad) = value.chars().find(|c| c.is_control()) {
        return Err(XpkgError::Kavrion(format!(
            "{what} contains control character U+{:04X}",
            bad as u32
        )));
    }

    Ok(())
}

/// A parsed KMA module dependency and its ALPM package dependency form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModuleDependency {
    /// Bare module name (without the `kavrion-module-` prefix).
    pub name: String,
    /// Dependency string emitted in `.PKGINFO` (`kavrion-module-<name>...`).
    pub package_dependency: String,
}

/// Parse a module dependency such as `foo`, `foo>=1.2.0` or `foo=1.0`.
///
/// The name is mapped to the package `kavrion-module-<name>`; any version
/// operator is preserved so ALPM can enforce it.
pub fn parse_module_dependency(raw: &str) -> XpkgResult<ModuleDependency> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Err(XpkgError::Kavrion(
            "module dependency must not be empty".into(),
        ));
    }
    if raw.chars().any(|c| c.is_control()) {
        return Err(XpkgError::Kavrion(format!(
            "module dependency '{raw}' contains a control character"
        )));
    }

    let mut name = raw;
    let mut constraint: Option<(&str, &str)> = None;

    for op in [">=", "<=", ">", "<", "="] {
        if let Some(pos) = raw.find(op) {
            name = &raw[..pos];
            constraint = Some((op, &raw[pos + op.len()..]));
            break;
        }
    }

    validate_name(name, "module dependency name")?;

    match constraint {
        Some((op, version)) => {
            validate_version(version, "module dependency version")?;
            Ok(ModuleDependency {
                name: name.to_string(),
                package_dependency: format!("kavrion-module-{name}{op}{version}"),
            })
        }
        None => Ok(ModuleDependency {
            name: name.to_string(),
            package_dependency: format!("kavrion-module-{name}"),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_valid_names() {
        for name in ["kavrion-kernel", "virtio-net", "foo.bar", "a_b+c", "x2"] {
            validate_name(name, "name").unwrap();
        }
    }

    #[test]
    fn rejects_invalid_names() {
        for name in ["", "Virtio", "-foo", "foo/bar", "../x", "foo bar", "ñ"] {
            assert!(validate_name(name, "name").is_err(), "accepted {name:?}");
        }
    }

    #[test]
    fn rejects_hyphenated_versions() {
        validate_version("1.2.3", "version").unwrap();
        validate_version("1:2.3.4+git", "version").unwrap();
        assert!(validate_version("1.2.3-rc1", "version").is_err());
        assert!(validate_version("", "version").is_err());
        assert!(validate_version("/tmp", "version").is_err());
    }

    #[test]
    fn validates_kernel_release() {
        validate_kernel_release("1.2.3-kavrion").unwrap();
        assert!(validate_kernel_release("1.2.3").is_err());
        assert!(validate_kernel_release("-kavrion").is_err());
        assert!(validate_kernel_release("1.2.3-rc1-kavrion").is_err());
    }

    #[test]
    fn parses_module_dependencies() {
        assert_eq!(
            parse_module_dependency("foo").unwrap(),
            ModuleDependency {
                name: "foo".into(),
                package_dependency: "kavrion-module-foo".into(),
            }
        );
        assert_eq!(
            parse_module_dependency("foo>=1.2.0").unwrap(),
            ModuleDependency {
                name: "foo".into(),
                package_dependency: "kavrion-module-foo>=1.2.0".into(),
            }
        );
        assert_eq!(
            parse_module_dependency("bar=1.0")
                .unwrap()
                .package_dependency,
            "kavrion-module-bar=1.0"
        );
    }

    #[test]
    fn rejects_bad_module_dependencies() {
        assert!(parse_module_dependency("").is_err());
        assert!(parse_module_dependency("foo>=").is_err());
        assert!(parse_module_dependency("foo bar").is_err());
        assert!(parse_module_dependency("foo/bar").is_err());
        assert!(parse_module_dependency("foo>=1.0-rc1").is_err());
    }

    #[test]
    fn validates_text_fields() {
        validate_text("A driver", "description", 64).unwrap();
        assert!(validate_text("", "description", 64).is_err());
        assert!(validate_text(" line", "description", 64).is_err());
        assert!(validate_text("two\nlines", "description", 64).is_err());
        assert!(validate_text("x", "description", 0).is_err());
    }
}
