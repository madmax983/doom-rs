//! `--install`: provision what a task needs before running it, so CI and a
//! fresh machine take the same path.
//!
//! Three kinds of prerequisite, each installed only when missing:
//! - **system packages**: ALSA headers + `pkg-config` on Linux (cpal links
//!   ALSA), installed with `apt-get` (via `sudo` when not root);
//! - **rustup components** (`rustfmt`, `clippy`, `llvm-tools-preview`) and
//!   **targets** (the bare-metal `nostd` target) on the toolchain cargo is
//!   running `xtask` under;
//! - **cargo plugins** (`cargo-hack`, `cargo-llvm-cov`), `cargo install
//!   --locked` at the versions pinned in [`PLUGINS`].
//!
//! Without `--install`, a task still checks its plugins and fails with an
//! install hint (see `check_plugins` in `main.rs`).

use smop::anyhow::bail;
use smop::{Context, Result, path, sh};

/// Cargo plugins a task may need, with the version `--install` pins.
///
/// A plugin already on `PATH` is left alone, whatever its version.
pub const PLUGINS: &[(&str, &str)] = &[("cargo-hack", "0.6.48"), ("cargo-llvm-cov", "0.9.4")];

/// Debian/Ubuntu packages providing the ALSA development files cpal needs.
pub const ALSA_PACKAGES: &[&str] = &["libasound2-dev", "pkg-config"];

/// Everything a task needs installed before it runs.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Needs {
    /// The ALSA dev headers (Linux only; other hosts need nothing).
    pub alsa: bool,
    /// rustup components for the active toolchain.
    pub components: Vec<&'static str>,
    /// Cargo plugin binaries (names from [`PLUGINS`]).
    pub plugins: Vec<&'static str>,
    /// rustup targets (standard libraries for cross builds).
    pub targets: Vec<&'static str>,
}

impl Needs {
    /// Fold `other` into `self`, keeping each item once.
    #[must_use]
    pub fn union(mut self, other: Self) -> Self {
        self.alsa |= other.alsa;
        for c in other.components {
            if !self.components.contains(&c) {
                self.components.push(c);
            }
        }
        for p in other.plugins {
            if !self.plugins.contains(&p) {
                self.plugins.push(p);
            }
        }
        for t in other.targets {
            if !self.targets.contains(&t) {
                self.targets.push(t);
            }
        }
        self
    }
}

/// The pinned version of `plugin`, if it is one `--install` knows.
pub fn pinned_version(plugin: &str) -> Option<&'static str> {
    PLUGINS
        .iter()
        .find(|(name, _)| *name == plugin)
        .map(|(_, version)| *version)
}

/// Install whatever in `needs` is missing.
pub fn install(needs: &Needs) -> Result<()> {
    if needs.alsa && cfg!(target_os = "linux") {
        install_alsa()?;
    }
    if !needs.components.is_empty() {
        install_components(&needs.components)?;
    }
    if !needs.targets.is_empty() {
        install_targets(&needs.targets)?;
    }
    for plugin in &needs.plugins {
        install_plugin(plugin)?;
    }
    Ok(())
}

/// `pkg-config --exists alsa`, treating a missing `pkg-config` as "no".
fn has_alsa() -> bool {
    path::which("pkg-config").is_ok()
        && sh::cmd("pkg-config")
            .args(["--exists", "alsa"])
            .success()
            .unwrap_or(false)
}

fn install_alsa() -> Result<()> {
    if has_alsa() {
        return Ok(());
    }
    if path::which("apt-get").is_err() {
        bail!(
            "ALSA development files are missing and this host has no apt-get; \
             install your distribution's ALSA -dev package and pkg-config"
        );
    }
    apt_get(&["update"])?;
    let mut install = vec!["install", "-y", "--no-install-recommends"];
    install.extend(ALSA_PACKAGES);
    apt_get(&install)
}

/// Run `apt-get` as root, through `sudo` when we are not root already.
fn apt_get(args: &[&str]) -> Result<()> {
    let is_root = sh::cmd("id")
        .arg("-u")
        .output()
        .is_ok_and(|uid| uid.trim() == "0");
    let cmd = if is_root {
        sh::cmd("apt-get")
    } else {
        sh::cmd("sudo").arg("apt-get")
    };
    cmd.args(args)
        .env("DEBIAN_FRONTEND", "noninteractive")
        .echo()
        .run()
        .context("installing ALSA development packages")
}

/// `rustup component add` is a no-op for components already installed.
fn install_components(components: &[&str]) -> Result<()> {
    if path::which("rustup").is_err() {
        bail!(
            "rustup is needed to add components {components:?}; \
             install them with your toolchain manager instead"
        );
    }
    sh::cmd("rustup")
        .args(["component", "add"])
        .args(components)
        .echo()
        .run()
}

/// `rustup target add` is a no-op for targets already installed.
fn install_targets(targets: &[&str]) -> Result<()> {
    if path::which("rustup").is_err() {
        bail!(
            "rustup is needed to add targets {targets:?}; \
             install their standard libraries with your toolchain manager instead"
        );
    }
    sh::cmd("rustup")
        .args(["target", "add"])
        .args(targets)
        .echo()
        .run()
}

fn install_plugin(plugin: &str) -> Result<()> {
    if path::which(plugin).is_ok() {
        return Ok(());
    }
    let version = pinned_version(plugin)
        .with_context(|| format!("no pinned version for cargo plugin {plugin}"))?;
    sh::cargo()
        .args(["install", "--locked", "--version", version, plugin])
        .echo()
        .run()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn union_keeps_each_item_once() {
        let a = Needs {
            alsa: false,
            components: vec!["clippy"],
            plugins: vec!["cargo-hack"],
            targets: vec!["thumbv7em-none-eabihf"],
        };
        let b = Needs {
            alsa: true,
            components: vec!["clippy", "rustfmt"],
            plugins: vec!["cargo-hack", "cargo-llvm-cov"],
            targets: vec!["thumbv7em-none-eabihf"],
        };
        let all = a.union(b);
        assert!(all.alsa);
        assert_eq!(all.components, ["clippy", "rustfmt"]);
        assert_eq!(all.plugins, ["cargo-hack", "cargo-llvm-cov"]);
        assert_eq!(all.targets, ["thumbv7em-none-eabihf"]);
    }

    #[test]
    fn every_plugin_is_pinned_to_an_exact_version() {
        for (name, version) in PLUGINS {
            assert!(name.starts_with("cargo-"), "{name}");
            assert_eq!(version.split('.').count(), 3, "{name} {version}");
            assert_eq!(pinned_version(name), Some(*version));
        }
        assert_eq!(pinned_version("cargo-nope"), None);
    }

    #[test]
    fn already_installed_plugins_are_skipped() {
        // `cargo` itself is always on PATH, so this must not try to install.
        assert!(install_plugin("cargo").is_ok());
    }
}
