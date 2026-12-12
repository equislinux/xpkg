//! End-to-end tests for the `xpkg kavrion` command namespace.
//!
//! Every test runs the real binary against temporary artifacts and an
//! isolated (missing) configuration file. No network, repository or signing
//! key is required.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use tempfile::TempDir;

struct Env {
    _tmp: TempDir,
    config: PathBuf,
    artifacts: PathBuf,
    out: PathBuf,
}

impl Env {
    fn new() -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let config = tmp.path().join("xpkg.conf");
        let artifacts = tmp.path().join("artifacts");
        let out = tmp.path().join("out");
        fs::create_dir_all(&artifacts).unwrap();
        Self {
            _tmp: tmp,
            config,
            artifacts,
            out,
        }
    }

    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_xpkg"))
            .arg("--config")
            .arg(&self.config)
            .args(args)
            .output()
            .expect("failed to run xpkg")
    }
}

fn assert_success(output: &Output) {
    assert!(
        output.status.success(),
        "xpkg failed with {:?}\nstdout: {}\nstderr: {}",
        output.status.code(),
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
}

fn assert_failure_contains(output: &Output, needle: &str) {
    assert!(!output.status.success(), "xpkg unexpectedly succeeded");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains(needle),
        "stderr did not contain {needle:?}: {stderr}"
    );
}

fn write_kernel_artifacts(dir: &Path) {
    fs::write(dir.join("kernel.efi"), b"synthetic kernel").unwrap();
    fs::write(dir.join("initramfs.cpio"), b"synthetic initramfs").unwrap();
    fs::write(dir.join("version"), "2.5.0\n").unwrap();
    fs::write(dir.join("abi"), "4\n").unwrap();
    fs::write(dir.join("arch"), "x86_64\n").unwrap();
    fs::write(dir.join("module-abi"), "1.5\n").unwrap();
}

fn write_module(dir: &Path, name: &str) -> (PathBuf, PathBuf) {
    let kmod = dir.join(format!("{name}.kmod"));
    let meta = dir.join(format!("{name}.toml"));
    fs::write(&kmod, b"synthetic KMA module payload").unwrap();
    fs::write(
        &meta,
        format!(
            r#"schema = 1
name = "{name}"
version = "0.3.0"
release = 2
description = "Synthetic module"
license = "GPL-3.0-or-later"
kernel = "2.5.0-kavrion"
abi_major = 1
abi_minor = 5
depends = ["helper>=0.1.0"]
params = ["queues=4"]
"#
        ),
    )
    .unwrap();
    (kmod, meta)
}

fn write_non_kavrion_package(path: &Path) {
    let pkginfo = "\
pkgname = hello\n\
pkgver = 1.0-1\n\
pkgdesc = Not a Kavrion package\n\
arch = x86_64\n\
license = MIT\n";

    let mut builder = tar::Builder::new(Vec::new());
    let mut header = tar::Header::new_gnu();
    header.set_size(pkginfo.len() as u64);
    header.set_mode(0o644);
    header.set_cksum();
    builder
        .append_data(&mut header, ".PKGINFO", pkginfo.as_bytes())
        .unwrap();

    let payload = b"hello\n";
    let mut header = tar::Header::new_gnu();
    header.set_size(payload.len() as u64);
    header.set_mode(0o755);
    header.set_cksum();
    builder
        .append_data(&mut header, "usr/bin/hello", &payload[..])
        .unwrap();

    let tar_bytes = builder.into_inner().unwrap();
    fs::write(path, zstd::encode_all(tar_bytes.as_slice(), 3).unwrap()).unwrap();
}

#[test]
fn builds_and_inspects_kernel_package() {
    let env = Env::new();
    write_kernel_artifacts(&env.artifacts);

    let artifacts = env.artifacts.to_string_lossy().to_string();
    let out = env.out.to_string_lossy().to_string();
    let output = env.run(&[
        "kavrion",
        "kernel",
        "--artifacts",
        &artifacts,
        "--outdir",
        &out,
        "--release",
        "3",
    ]);
    assert_success(&output);

    let package = env.out.join("kavrion-kernel-2.5.0-3-x86_64.xp");
    assert!(package.exists(), "missing {}", package.display());

    // `xpkg info --files` must see the KBI layout.
    let package_str = package.to_string_lossy().to_string();
    let info = env.run(&["info", &package_str, "--files"]);
    assert_success(&info);
    let stdout = String::from_utf8_lossy(&info.stdout);
    for expected in [
        "usr/lib/kavrion/kernel/2.5.0-kavrion/kernel.efi",
        "usr/lib/kavrion/kernel/2.5.0-kavrion/initramfs.cpio",
        "usr/lib/kavrion/kernel/2.5.0-kavrion/module-abi",
    ] {
        assert!(
            stdout.contains(expected),
            "info output missing {expected}: {stdout}"
        );
    }

    let inspect = env.run(&["kavrion", "inspect", &package_str, "--json"]);
    assert_success(&inspect);
    let report: serde_json::Value =
        serde_json::from_slice(&inspect.stdout).expect("inspection JSON");
    assert_eq!(report["kind"], "kernel");
    assert_eq!(report["name"], "kavrion-kernel");
    assert_eq!(report["version"], "2.5.0");
    assert_eq!(report["release"], "3");
    assert_eq!(report["kernel_release"], "2.5.0-kavrion");
    assert_eq!(report["kernel_abi"], 4);
    assert_eq!(report["module_abi"]["major"], 1);
    assert_eq!(report["module_abi"]["minor"], 5);
    assert_eq!(report["artifacts"].as_array().unwrap().len(), 7);
    let provides = report["provides"].as_array().unwrap();
    assert!(provides.iter().any(|value| value == "linux"));
    assert!(provides.iter().any(|value| value == "kavrion-kernel-abi=4"));
    assert!(provides
        .iter()
        .any(|value| value == "kavrion-kernel=2.5.0-kavrion"));
}

#[test]
fn builds_and_inspects_module_package() {
    let env = Env::new();
    let (kmod, meta) = write_module(&env.artifacts, "virtio-net");

    let kmod = kmod.to_string_lossy().to_string();
    let meta = meta.to_string_lossy().to_string();
    let out = env.out.to_string_lossy().to_string();
    let output = env.run(&[
        "kavrion", "module", "--kmod", &kmod, "--meta", &meta, "--outdir", &out,
    ]);
    assert_success(&output);

    let package = env.out.join("kavrion-module-virtio-net-0.3.0-2-x86_64.xp");
    assert!(package.exists(), "missing {}", package.display());
    let package_str = package.to_string_lossy().to_string();

    let info = env.run(&["info", &package_str, "--files"]);
    assert_success(&info);
    let stdout = String::from_utf8_lossy(&info.stdout);
    for expected in [
        "usr/lib/kavrion/modules/2.5.0-kavrion/virtio-net.kmod",
        "usr/lib/kavrion/modules/2.5.0-kavrion/virtio-net.toml",
    ] {
        assert!(
            stdout.contains(expected),
            "info output missing {expected}: {stdout}"
        );
    }

    let human = env.run(&["kavrion", "inspect", &package_str]);
    assert_success(&human);
    let human = String::from_utf8_lossy(&human.stdout);
    assert!(human.contains("module"), "{human}");
    assert!(human.contains("2.5.0-kavrion"), "{human}");
    assert!(
        human.contains("kavrion-module(virtio-net=0.3.0)"),
        "{human}"
    );

    let inspect = env.run(&["kavrion", "inspect", &package_str, "--json"]);
    assert_success(&inspect);
    let report: serde_json::Value =
        serde_json::from_slice(&inspect.stdout).expect("inspection JSON");
    assert_eq!(report["kind"], "module");
    assert_eq!(report["name"], "virtio-net");
    assert_eq!(report["kernel"], "2.5.0-kavrion");
    assert_eq!(report["abi_major"], 1);
    assert_eq!(report["abi_minor"], 5);
    assert_eq!(report["module_depends"][0], "helper>=0.1.0");
    assert_eq!(report["parameters"][0], "queues=4");
    assert_eq!(report["artifacts"].as_array().unwrap().len(), 2);
    let depends = report["depends"].as_array().unwrap();
    assert!(depends
        .iter()
        .any(|value| value == "kavrion-kernel=2.5.0-kavrion"));
    assert!(depends
        .iter()
        .any(|value| value == "kavrion-module-helper>=0.1.0"));
}

#[test]
fn rejects_invalid_kernel_and_module_artifacts() {
    let env = Env::new();
    write_kernel_artifacts(&env.artifacts);
    fs::write(env.artifacts.join("initramfs.cpio"), b"").unwrap();

    let artifacts = env.artifacts.to_string_lossy().to_string();
    let out = env.out.to_string_lossy().to_string();
    let output = env.run(&[
        "kavrion",
        "kernel",
        "--artifacts",
        &artifacts,
        "--outdir",
        &out,
    ]);
    assert_failure_contains(&output, "is empty");

    fs::write(env.artifacts.join("initramfs.cpio"), b"initramfs").unwrap();
    let (kmod, meta) = write_module(&env.artifacts, "virtio-net");
    let valid = fs::read_to_string(&meta).unwrap();
    fs::write(
        &meta,
        valid.replace("name = \"virtio-net\"", "name = \"other\""),
    )
    .unwrap();

    let kmod = kmod.to_string_lossy().to_string();
    let meta = meta.to_string_lossy().to_string();
    let output = env.run(&[
        "kavrion", "module", "--kmod", &kmod, "--meta", &meta, "--outdir", &out,
    ]);
    assert_failure_contains(&output, "must be named");
}

#[test]
fn rejects_non_kavrion_package_on_inspect() {
    let env = Env::new();
    let package = env.out.join("hello-1.0-1-x86_64.xp");
    fs::create_dir_all(&env.out).unwrap();
    write_non_kavrion_package(&package);

    let package = package.to_string_lossy().to_string();
    let output = env.run(&["kavrion", "inspect", &package]);
    assert_failure_contains(&output, "is not a Kavrion package");
}

#[test]
fn sign_without_configured_key_fails_cleanly() {
    let env = Env::new();
    write_kernel_artifacts(&env.artifacts);

    let artifacts = env.artifacts.to_string_lossy().to_string();
    let out = env.out.to_string_lossy().to_string();
    let output = env.run(&[
        "kavrion",
        "kernel",
        "--artifacts",
        &artifacts,
        "--outdir",
        &out,
        "--sign",
    ]);
    assert_failure_contains(&output, "sign_key");
}
