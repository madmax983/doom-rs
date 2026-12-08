//! The `verify` task: run the [Verus](https://github.com/verus-lang/verus)
//! verifier over every crate's `src/proofs.rs`.
//!
//! The proofs are standalone files (`#![cfg(verus_keep_ghost)]`), so each is
//! checked with `verus --crate-type lib <file>`, exactly what the crates'
//! `DOOM_VERIFY=1` build scripts run.
//!
//! Which `verus` runs, first match wins:
//! 1. the `VERUS` environment variable (a path to the binary);
//! 2. the pinned release under `target/verus/<release>/`, downloaded there by
//!    `--install` (the pin is `xtask/verus-release.txt`);
//! 3. `verus` on `PATH`;
//! 4. `C:\Users\markm\verus\verus.exe` on Windows.
//!
//! A pinned install also gets the rustup toolchain that release was built
//! against (Verus links to that toolchain's `rustc_driver`).

use std::path::{Path, PathBuf};

use smop::anyhow::bail;
use smop::{Context, Result, fs, path, sh};

/// The pinned Verus release: the tag is `release/<this>` on verus-lang/verus.
///
/// Read from `xtask/verus-release.txt` so CI can key its download cache on
/// that one file.
pub fn release() -> &'static str {
    include_str!("../verus-release.txt").trim()
}

/// The pre-`--install` fallback path on Mark's Windows machine (matches the
/// crates' build scripts).
const WINDOWS_FALLBACK: &str = r"C:\Users\markm\verus\verus.exe";

/// Verus's name for a host platform in its release asset names, from Rust's
/// `std::env::consts::{OS, ARCH}` spellings.
pub fn platform(os: &str, arch: &str) -> Result<String> {
    let arch = match arch {
        "x86_64" => "x86",
        "aarch64" => "arm64",
        other => bail!("Verus publishes no release for CPU architecture {other:?}"),
    };
    let os = match os {
        "linux" => "linux",
        "macos" => "macos",
        "windows" => "win",
        other => bail!("Verus publishes no release for OS {other:?}"),
    };
    Ok(format!("{arch}-{os}"))
}

/// Download URL of a release's zip for `platform`.
pub fn asset_url(release: &str, platform: &str) -> String {
    format!(
        "https://github.com/verus-lang/verus/releases/download/release%2F{release}/\
         verus-{release}-{platform}.zip"
    )
}

/// Where `--install` unpacks a release.
pub fn install_dir(root: &Path, release: &str) -> PathBuf {
    root.join("target").join("verus").join(release)
}

/// Directory inside [`install_dir`] that the zip unpacks to.
fn unpacked_dir(root: &Path, release: &str, platform: &str) -> PathBuf {
    install_dir(root, release).join(format!("verus-{platform}"))
}

/// `name` with the host's executable suffix.
fn exe(name: &str) -> String {
    format!("{name}{}", std::env::consts::EXE_SUFFIX)
}

/// The rustup toolchain a release needs, from its `version.json`.
///
/// The file says e.g. `"toolchain": "1.99.1-x86_64-unknown-linux-gnu
/// (overridden by environment variable RUSTUP_TOOLCHAIN)"`; the toolchain is
/// the first word.
pub fn toolchain(version_json: &str) -> Result<String> {
    let value: smop::serde_json::Value =
        smop::serde_json::from_str(version_json).context("version.json is not JSON")?;
    value["verus"]["toolchain"]
        .as_str()
        .and_then(|s| s.split_whitespace().next())
        .map(str::to_owned)
        .context("version.json has no verus.toolchain")
}

/// Every `crates/*/src/proofs.rs` under `root`, sorted.
pub fn proof_files(root: &Path) -> Result<Vec<PathBuf>> {
    let crates = root.join("crates");
    let entries =
        std::fs::read_dir(&crates).with_context(|| format!("cannot list {}", crates.display()))?;
    let mut files = Vec::new();
    for entry in entries {
        let proofs = entry?.path().join("src").join("proofs.rs");
        if proofs.is_file() {
            files.push(proofs);
        }
    }
    files.sort();
    Ok(files)
}

/// Run Verus over every proof file, reporting all failures, not just the
/// first.
pub fn verify(root: &Path, install: bool) -> Result<()> {
    let verus = locate(root, install)?;
    let files = proof_files(root)?;
    if files.is_empty() {
        bail!("no crates/*/src/proofs.rs to verify");
    }

    let mut failed = Vec::new();
    for file in &files {
        let rel = file.strip_prefix(root).unwrap_or(file);
        let status = sh::cmd(&verus)
            .args(["--crate-type", "lib"])
            .arg(rel)
            .dir(root)
            // `cargo xtask` runs under cargo's toolchain; Verus picks its own.
            .env_remove("RUSTUP_TOOLCHAIN")
            .echo()
            .status()?;
        if !status.success() {
            failed.push(rel.display().to_string());
        }
    }
    if !failed.is_empty() {
        bail!("Verus verification failed: {}", failed.join(", "));
    }
    println!("xtask: Verus verified {} proof file(s)", files.len());
    Ok(())
}

/// Find the `verus` binary (see the module docs for the order), installing
/// the pinned release first when `install` is set.
fn locate(root: &Path, install: bool) -> Result<PathBuf> {
    if let Some(explicit) = std::env::var_os("VERUS") {
        return Ok(PathBuf::from(explicit));
    }

    let release = release();
    let platform = platform(std::env::consts::OS, std::env::consts::ARCH)?;
    let dir = unpacked_dir(root, release, &platform);
    let pinned = dir.join(exe("verus"));
    if install && !pinned.is_file() {
        download(root, release, &platform)?;
    }
    if pinned.is_file() {
        ensure_toolchain(&dir)?;
        return Ok(pinned);
    }

    if let Ok(on_path) = path::which("verus") {
        return Ok(on_path);
    }
    if cfg!(windows) && Path::new(WINDOWS_FALLBACK).is_file() {
        return Ok(PathBuf::from(WINDOWS_FALLBACK));
    }
    bail!(
        "Verus not found: set VERUS, put `verus` on PATH, or run \
         `cargo xtask verify --install` to fetch release {release}"
    )
}

/// Download and unpack the pinned release into [`install_dir`].
///
/// Shells out to `curl` and `unzip` (`tar` on Windows, whose bsdtar reads
/// zips) rather than linking an HTTP + zip stack into every xtask build;
/// `unzip` also keeps the programs' executable bits.
fn download(root: &Path, release: &str, platform: &str) -> Result<()> {
    let dir = install_dir(root, release);
    fs::create_dir_all(&dir)?;
    let zip = dir.join(format!("verus-{release}-{platform}.zip"));
    if !zip.is_file() {
        let partial = zip.with_extension("zip.part");
        sh::cmd("curl")
            .args([
                "--fail",
                "--location",
                "--silent",
                "--show-error",
                "--retry",
                "3",
            ])
            .arg("--output")
            .arg(&partial)
            .arg(asset_url(release, platform))
            .echo()
            .run()
            .context("downloading Verus needs curl")?;
        fs::rename(&partial, &zip)?;
    }
    let unpack = if cfg!(windows) {
        sh::cmd("tar").arg("-xf").arg(&zip).arg("-C").arg(&dir)
    } else {
        sh::cmd("unzip")
            .args(["-q", "-o"])
            .arg(&zip)
            .arg("-d")
            .arg(&dir)
    };
    unpack.echo().run().context("unpacking the Verus release")?;
    // Keep only the unpacked tree (this is what CI caches).
    fs::remove(&zip)
}

/// Install the rustup toolchain the release at `dir` needs, if missing.
fn ensure_toolchain(dir: &Path) -> Result<()> {
    let toolchain = toolchain(&fs::read_string(dir.join("version.json"))?)?;
    let installed = sh::cmd("rustup")
        .args(["toolchain", "list"])
        .output()
        .context("rustup is needed to install the Verus toolchain")?;
    if installed.lines().any(|l| l.starts_with(&toolchain)) {
        return Ok(());
    }
    sh::cmd("rustup")
        .args(["toolchain", "install", &toolchain, "--profile", "minimal"])
        .echo()
        .run()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn release_pin_is_one_version() {
        let pin = release();
        assert!(pin.starts_with("0."), "{pin:?}");
        assert!(!pin.contains(char::is_whitespace), "{pin:?}");
    }

    #[test]
    fn maps_host_platforms_to_asset_names() {
        assert_eq!(platform("linux", "x86_64").unwrap(), "x86-linux");
        assert_eq!(platform("macos", "aarch64").unwrap(), "arm64-macos");
        assert_eq!(platform("windows", "x86_64").unwrap(), "x86-win");
        assert!(platform("freebsd", "x86_64").is_err());
        assert!(platform("linux", "riscv64").is_err());
    }

    #[test]
    fn asset_url_names_tag_and_platform() {
        assert_eq!(
            asset_url("0.2026.11.02.8bf68ee", "x86-linux"),
            "https://github.com/verus-lang/verus/releases/download/\
             release%2F0.2026.11.02.8bf68ee/verus-0.2026.11.02.8bf68ee-x86-linux.zip"
        );
    }

    #[test]
    fn install_lives_under_target() {
        let dir = unpacked_dir(Path::new("/ws"), "0.1", "x86-linux");
        assert_eq!(dir, Path::new("/ws/target/verus/0.1/verus-x86-linux"));
    }

    #[test]
    fn reads_toolchain_from_version_json() {
        let json = r#"{"verus": {"version": "0.2026.11.02.8bf68ee",
            "toolchain": "1.99.1-x86_64-unknown-linux-gnu (overridden by environment variable RUSTUP_TOOLCHAIN)"}}"#;
        assert_eq!(toolchain(json).unwrap(), "1.99.1-x86_64-unknown-linux-gnu");
        assert!(toolchain(r#"{"verus": {}}"#).is_err());
        assert!(toolchain("not json").is_err());
    }

    #[test]
    fn finds_every_crate_proof_file() {
        let root = path::workspace_root().unwrap();
        let files = proof_files(&root).unwrap();
        let rel: Vec<_> = files
            .iter()
            .map(|f| f.strip_prefix(&root).unwrap().to_path_buf())
            .collect();
        assert!(rel.contains(&Path::new("crates/doom-game/src/proofs.rs").to_path_buf()));
        assert!(rel.contains(&Path::new("crates/doom-types/src/proofs.rs").to_path_buf()));
        assert!(rel.is_sorted());
    }
}
