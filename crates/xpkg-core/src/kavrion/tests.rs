//! Cross-module tests for Kavrion packaging.

use std::fs;

use super::{build_kernel_package, build_module_package, inspect_package, ModuleAbi};
use crate::config::XpkgConfig;
use crate::kavrion::KavrionInspection;

fn kernel_artifacts(dir: &std::path::Path) {
    fs::create_dir_all(dir).unwrap();
    fs::write(dir.join("kernel.efi"), b"kernel payload").unwrap();
    fs::write(dir.join("initramfs.cpio"), b"initramfs payload").unwrap();
    fs::write(dir.join("version"), "3.1.4\n").unwrap();
    fs::write(dir.join("abi"), "2\n").unwrap();
    fs::write(dir.join("arch"), "x86_64\n").unwrap();
    fs::write(dir.join("module-abi"), "1.3\n").unwrap();
    fs::write(dir.join("pkgbase"), "kavrion-kernel\n").unwrap();
}

#[test]
fn kernel_and_module_metadata_agree() {
    let tmp = tempfile::tempdir().unwrap();
    let artifacts = tmp.path().join("artifacts");
    kernel_artifacts(&artifacts);

    let kernel = build_kernel_package(&XpkgConfig::default(), &artifacts, tmp.path(), 1).unwrap();
    let kernel_info = match inspect_package(&kernel.output.archive_path).unwrap() {
        KavrionInspection::Kernel(info) => info,
        KavrionInspection::Module(_) => panic!("expected kernel"),
    };
    assert_eq!(kernel_info.kernel_release, "3.1.4-kavrion");
    assert_eq!(kernel_info.module_abi, ModuleAbi { major: 1, minor: 3 });
    assert!(kernel_info
        .provides
        .contains(&"kavrion-kernel=3.1.4-kavrion".to_string()));

    let kmod = tmp.path().join("virtio-net.kmod");
    let meta = tmp.path().join("virtio-net.toml");
    fs::write(&kmod, b"module payload").unwrap();
    fs::write(
        &meta,
        r#"schema = 1
name = "virtio-net"
version = "0.2.0"
release = 4
description = "Virtual network driver"
license = "GPL-3.0-or-later"
kernel = "3.1.4-kavrion"
abi_major = 1
abi_minor = 3
depends = ["net-core>=0.1.0"]
params = ["queues=4"]
"#,
    )
    .unwrap();

    let module = build_module_package(&XpkgConfig::default(), &kmod, &meta, tmp.path()).unwrap();
    let module_info = match inspect_package(&module.output.archive_path).unwrap() {
        KavrionInspection::Module(info) => info,
        KavrionInspection::Kernel(_) => panic!("expected module"),
    };

    assert_eq!(module_info.kernel, kernel_info.kernel_release);
    assert!(kernel_info
        .provides
        .iter()
        .any(|provide| provide == &format!("kavrion-kernel={}", module_info.kernel)));
    assert!(module_info
        .depends
        .iter()
        .any(|depend| depend == &format!("kavrion-kernel={}", module_info.kernel)));
    assert!(module_info
        .provides
        .contains(&"kavrion-module(virtio-net=0.2.0)".to_string()));
}

#[test]
fn module_abi_parsing_is_strict() {
    assert_eq!(
        ModuleAbi::parse("1.2").unwrap(),
        ModuleAbi { major: 1, minor: 2 }
    );
    assert_eq!(
        ModuleAbi::parse("2").unwrap(),
        ModuleAbi { major: 2, minor: 0 }
    );
    assert_eq!(
        ModuleAbi::parse("KMA 1").unwrap(),
        ModuleAbi { major: 1, minor: 0 }
    );
    assert_eq!(
        ModuleAbi::parse("KMA 1.5").unwrap(),
        ModuleAbi { major: 1, minor: 5 }
    );
    for raw in ["", "0.1", "1.2.3", "1.x", "-1"] {
        assert!(ModuleAbi::parse(raw).is_err(), "accepted {raw:?}");
    }
}
