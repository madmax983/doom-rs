//! `cargo xtask`: the doom-rs CI gates, runnable locally.
//!
//! Every gate the GitHub Actions workflow runs is a task here, so a green
//! `cargo xtask ci` on a laptop means a green pipeline. Commands go through
//! [`smop::sh`], which echoes each one and turns a failing exit status into an
//! error carrying that status.
//!
//! ```text
//! cargo xtask fmt [--fix]          rustfmt check (or apply with --fix)
//! cargo xtask clippy               clippy, all targets + features, -D warnings
//! cargo xtask test                 workspace tests with all features
//! cargo xtask features             cargo-hack feature matrix (clippy + tests)
//! cargo xtask nostd                engine crates without std, for a bare-metal target
//! cargo xtask coverage [--fail-under PCT] [--lcov]
//!                                  llvm-cov line coverage with a floor
//! cargo xtask verify               Verus proofs
//! cargo xtask ci                   all of the above, in pipeline order
//! ```
//!
//! Every task also takes `--install`, which first provisions what it needs
//! (ALSA headers, rustup components, pinned cargo plugins, the pinned Verus
//! release; see [`setup`] and [`verus`]). CI runs `cargo xtask <task>
//! --install`, so the workflow holds no build logic of its own.
//!
//! `coverage --lcov` also appends a summary table to `$GITHUB_STEP_SUMMARY`
//! when that is set (GitHub Actions sets it), even when the floor fails.

use std::path::Path;
use std::process::ExitCode;

use smop::anyhow::{anyhow, bail};
use smop::{Context, Result, path, sh};

mod setup;
mod verus;

use setup::Needs;

/// Minimum workspace line coverage (percent) the `coverage` gate enforces.
///
/// The baseline measured when this gate was added was 88.2% of lines; the
/// floor sits just under it so coverage can only go up. Raise it as tests land.
const COVERAGE_FLOOR: u8 = 87;

/// The bare-metal target `nostd` builds for: no `std` exists there, so any std
/// use that leaks into an engine crate (or a dependency) fails to compile.
const NO_STD_TARGET: &str = "thumbv7em-none-eabihf";

/// The engine crates that must build without std (see ADR 0011). The
/// frontends (`doom-app`, `doom-tui`, `doom-present`, `doom-audio`,
/// `doom-net`) need an OS and stay std-only.
const NO_STD_CRATES: &[&str] = &[
    "doom-types",
    "doom-wad",
    "doom-map",
    "doom-game",
    "doom-renderer",
    "doom-demo",
];

/// Where `coverage --lcov` writes its report, relative to the workspace root.
const LCOV_PATH: &str = "target/lcov.info";

/// A CI gate that `cargo xtask` can run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Task {
    /// `cargo fmt` over the workspace.
    Fmt { fix: bool },
    /// `cargo clippy` with every target and feature, warnings denied.
    Clippy,
    /// The workspace test suite with every feature enabled.
    Test,
    /// cargo-hack: clippy over the feature powerset, tests per feature.
    Features,
    /// The engine crates built for [`NO_STD_TARGET`] with no default features.
    NoStd,
    /// cargo-llvm-cov line coverage, failing below `fail_under` percent.
    Coverage { fail_under: u8, lcov: bool },
    /// Verus over every `crates/*/src/proofs.rs` (see [`verus`]).
    Verify,
    /// Every gate in pipeline order.
    Ci,
}

/// A parsed command line: the task, and whether to `--install` its needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Invocation {
    task: Task,
    install: bool,
}

/// One cargo invocation in a task's plan.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Step {
    /// Arguments after `cargo`, e.g. `["clippy", "--workspace"]`.
    args: Vec<String>,
    /// The cargo plugin binary this step needs on `PATH`, if any.
    plugin: Option<&'static str>,
}

impl Step {
    fn cargo(args: &[&str]) -> Self {
        Self {
            args: args.iter().map(ToString::to_string).collect(),
            plugin: None,
        }
    }

    fn plugin(plugin: &'static str, args: &[&str]) -> Self {
        Self {
            plugin: Some(plugin),
            ..Self::cargo(args)
        }
    }
}

const USAGE: &str = "usage: cargo xtask <fmt [--fix] | clippy | test | features | nostd | \
                     coverage [--fail-under PCT] [--lcov] | verify | ci> [--install]";

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("xtask: {err:#}");
            ExitCode::from(sh::exit_code(&err).unwrap_or(1))
        }
    }
}

fn run() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Invocation { task, install } = parse_args(&args)?;
    let root = path::workspace_root()?;

    if install {
        setup::install(&needs(task))?;
    }
    match task {
        Task::Verify => verus::verify(&root, install),
        Task::Ci => {
            run_steps(&root, plan(Task::Ci))?;
            write_coverage_summary(&root)?;
            // `ci` is the whole pipeline, so it always fetches Verus.
            verus::verify(&root, true)
        }
        Task::Coverage { lcov, .. } => {
            let gate = run_steps(&root, plan(task));
            // Report even when the floor fails: that is when it matters.
            if lcov {
                write_coverage_summary(&root)?;
            }
            gate
        }
        _ => run_steps(&root, plan(task)),
    }
}

/// What `--install` provisions for a task.
fn needs(task: Task) -> Needs {
    let components = |c: &[&'static str]| c.to_vec();
    match task {
        Task::Fmt { .. } => Needs {
            components: components(&["rustfmt"]),
            ..Needs::default()
        },
        Task::Clippy => Needs {
            alsa: true,
            components: components(&["clippy"]),
            ..Needs::default()
        },
        Task::Test => Needs {
            alsa: true,
            ..Needs::default()
        },
        Task::Features => Needs {
            alsa: true,
            components: components(&["clippy"]),
            plugins: vec!["cargo-hack"],
            ..Needs::default()
        },
        Task::NoStd => Needs {
            targets: vec![NO_STD_TARGET],
            ..Needs::default()
        },
        Task::Coverage { .. } => Needs {
            alsa: true,
            components: components(&["llvm-tools-preview"]),
            plugins: vec!["cargo-llvm-cov"],
            ..Needs::default()
        },
        // Verus brings its own toolchain (see `verus::verify`).
        Task::Verify => Needs::default(),
        Task::Ci => [
            Task::Fmt { fix: false },
            Task::Clippy,
            Task::Test,
            Task::Features,
            Task::NoStd,
            Task::Coverage {
                fail_under: COVERAGE_FLOOR,
                lcov: true,
            },
        ]
        .into_iter()
        .map(needs)
        .fold(Needs::default(), Needs::union),
    }
}

/// Append the llvm-cov summary table to `$GITHUB_STEP_SUMMARY`, if set.
///
/// Locally (no variable) this does nothing: `coverage` without `--lcov`
/// already prints the summary.
fn write_coverage_summary(root: &Path) -> Result<()> {
    let Some(summary) = std::env::var_os("GITHUB_STEP_SUMMARY") else {
        return Ok(());
    };
    let report = sh::cargo()
        .args(["llvm-cov", "report", "--summary-only"])
        .dir(root)
        .echo()
        .output()?;
    println!("{report}");
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&summary)
        .with_context(|| format!("cannot open {}", Path::new(&summary).display()))?;
    std::io::Write::write_all(&mut file, step_summary(&report).as_bytes())
        .context("writing the step summary")
}

/// The coverage report as a Markdown block for a GitHub step summary.
fn step_summary(report: &str) -> String {
    format!("### Coverage\n\n```\n{}\n```\n", report.trim_end())
}

/// Run a task's cargo steps in order, after checking its plugins exist.
fn run_steps(root: &Path, steps: Vec<Step>) -> Result<()> {
    check_plugins(&steps)?;
    for step in steps {
        sh::cargo().args(&step.args).dir(root).echo().run()?;
    }
    Ok(())
}

/// Parse the command line (without the program name) into a [`Task`].
fn parse_args(args: &[String]) -> Result<Invocation> {
    let mut it = args.iter().map(String::as_str);
    let name = it.next().ok_or_else(|| anyhow!("no task given\n{USAGE}"))?;
    let mut rest: Vec<&str> = it.collect();
    let before = rest.len();
    rest.retain(|a| *a != "--install");
    let install = match before - rest.len() {
        0 => false,
        1 => true,
        _ => bail!("--install given more than once\n{USAGE}"),
    };

    let task = match name {
        "fmt" => Task::Fmt {
            fix: take_flag(&rest, "--fix")?,
        },
        "clippy" => Task::Clippy,
        "test" => Task::Test,
        "features" => Task::Features,
        "nostd" => Task::NoStd,
        "coverage" => parse_coverage(&rest)?,
        "verify" => Task::Verify,
        "ci" => Task::Ci,
        "-h" | "--help" | "help" => bail!("{USAGE}"),
        other => bail!("unknown task {other:?}\n{USAGE}"),
    };
    if !matches!(task, Task::Fmt { .. } | Task::Coverage { .. }) && !rest.is_empty() {
        bail!("task {name:?} takes no arguments, got {rest:?}\n{USAGE}");
    }
    Ok(Invocation { task, install })
}

/// `true` if `flag` is the only argument, `false` if there are none.
fn take_flag(rest: &[&str], flag: &str) -> Result<bool> {
    match rest {
        [] => Ok(false),
        [only] if *only == flag => Ok(true),
        _ => bail!("expected at most {flag}, got {rest:?}\n{USAGE}"),
    }
}

fn parse_coverage(rest: &[&str]) -> Result<Task> {
    let mut fail_under = COVERAGE_FLOOR;
    let mut lcov = false;
    let mut it = rest.iter();
    while let Some(&arg) = it.next() {
        match arg {
            "--lcov" => lcov = true,
            "--fail-under" => {
                let pct = it.next().context("--fail-under needs a percentage")?;
                fail_under = pct
                    .parse()
                    .ok()
                    .filter(|p| *p <= 100)
                    .with_context(|| format!("--fail-under expects 0-100, got {pct:?}"))?;
            }
            other => bail!("unknown coverage option {other:?}\n{USAGE}"),
        }
    }
    Ok(Task::Coverage { fail_under, lcov })
}

/// The cargo invocations a task runs, in order.
///
/// `verify` runs Verus rather than cargo, so it has no cargo steps; `ci`
/// runs it after these (see [`run`]).
fn plan(task: Task) -> Vec<Step> {
    match task {
        Task::Verify => Vec::new(),
        Task::Fmt { fix: false } => vec![Step::cargo(&["fmt", "--all", "--check"])],
        Task::Fmt { fix: true } => vec![Step::cargo(&["fmt", "--all"])],
        Task::Clippy => vec![Step::cargo(&[
            "clippy",
            "--workspace",
            "--all-targets",
            "--all-features",
            "--locked",
            "--",
            "-D",
            "warnings",
        ])],
        Task::Test => vec![Step::cargo(&[
            "test",
            "--workspace",
            "--all-features",
            "--locked",
        ])],
        Task::Features => vec![
            // Every combination must build and lint clean; this is cheap
            // (check-only) and catches cfg-gated code rotting.
            Step::plugin(
                "cargo-hack",
                &[
                    "hack",
                    "clippy",
                    "--workspace",
                    "--all-targets",
                    "--feature-powerset",
                    "--locked",
                    "--",
                    "-D",
                    "warnings",
                ],
            ),
            // Tests once per feature (plus no-default-features), which keeps
            // the run linear in the number of features.
            Step::plugin(
                "cargo-hack",
                &["hack", "test", "--workspace", "--each-feature", "--locked"],
            ),
        ],
        Task::NoStd => {
            let mut args = vec![
                "build",
                "--target",
                NO_STD_TARGET,
                "--no-default-features",
                "--locked",
            ];
            for krate in NO_STD_CRATES {
                args.extend(["-p", krate]);
            }
            vec![Step::cargo(&args)]
        }
        Task::Coverage { fail_under, lcov } => {
            let floor = fail_under.to_string();
            let mut args = vec![
                "llvm-cov",
                "--workspace",
                "--all-features",
                "--locked",
                "--exclude",
                "xtask",
                "--fail-under-lines",
                &floor,
            ];
            if lcov {
                args.extend(["--lcov", "--output-path", LCOV_PATH]);
            } else {
                args.push("--summary-only");
            }
            vec![Step::plugin("cargo-llvm-cov", &args)]
        }
        Task::Ci => [
            Task::Fmt { fix: false },
            Task::Clippy,
            Task::Test,
            Task::Features,
            Task::NoStd,
            Task::Coverage {
                fail_under: COVERAGE_FLOOR,
                lcov: true,
            },
        ]
        .into_iter()
        .flat_map(plan)
        .collect(),
    }
}

/// Fail early, with an install hint, if a step needs a missing cargo plugin.
fn check_plugins(steps: &[Step]) -> Result<()> {
    let mut missing: Vec<&str> = steps
        .iter()
        .filter_map(|s| s.plugin)
        .filter(|p| path::which(p).is_err())
        .collect();
    missing.dedup();
    if missing.is_empty() {
        return Ok(());
    }
    bail!(
        "missing cargo plugin(s): {}\ninstall with: cargo install --locked {}",
        missing.join(", "),
        missing.join(" ")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(ToString::to_string).collect()
    }

    fn parse(list: &[&str]) -> Result<Task> {
        parse_args(&args(list)).map(|inv| inv.task)
    }

    #[test]
    fn parses_every_task() {
        assert_eq!(parse(&["fmt"]).unwrap(), Task::Fmt { fix: false });
        assert_eq!(parse(&["fmt", "--fix"]).unwrap(), Task::Fmt { fix: true });
        assert_eq!(parse(&["clippy"]).unwrap(), Task::Clippy);
        assert_eq!(parse(&["test"]).unwrap(), Task::Test);
        assert_eq!(parse(&["features"]).unwrap(), Task::Features);
        assert_eq!(parse(&["nostd"]).unwrap(), Task::NoStd);
        assert_eq!(parse(&["ci"]).unwrap(), Task::Ci);
        assert_eq!(parse(&["verify"]).unwrap(), Task::Verify);
        assert_eq!(
            parse(&["coverage"]).unwrap(),
            Task::Coverage {
                fail_under: COVERAGE_FLOOR,
                lcov: false
            }
        );
        assert_eq!(
            parse(&["coverage", "--lcov", "--fail-under", "90"]).unwrap(),
            Task::Coverage {
                fail_under: 90,
                lcov: true
            }
        );
    }

    #[test]
    fn rejects_bad_input() {
        assert!(parse(&[]).is_err());
        assert!(parse(&["deploy"]).is_err());
        assert!(parse(&["clippy", "--fix"]).is_err());
        assert!(parse(&["fmt", "--check"]).is_err());
        assert!(parse(&["coverage", "--fail-under"]).is_err());
        assert!(parse(&["coverage", "--fail-under", "101"]).is_err());
        assert!(parse(&["coverage", "--fail-under", "lots"]).is_err());
        assert!(parse(&["coverage", "--html"]).is_err());
        assert!(parse(&["verify", "--fix"]).is_err());
        assert!(parse(&["verify", "--install", "--install"]).is_err());
        assert!(parse(&["test", "--lcov", "--install"]).is_err());
    }

    #[test]
    fn install_flag_works_on_every_task() {
        for list in [
            &["fmt", "--install"][..],
            &["fmt", "--install", "--fix"],
            &["clippy", "--install"],
            &["test", "--install"],
            &["features", "--install"],
            &["nostd", "--install"],
            &["coverage", "--lcov", "--install"],
            &["verify", "--install"],
            &["ci", "--install"],
        ] {
            let inv = parse_args(&args(list)).unwrap();
            assert!(inv.install, "{list:?}");
        }
        assert_eq!(
            parse_args(&args(&["fmt", "--install", "--fix"]))
                .unwrap()
                .task,
            Task::Fmt { fix: true }
        );
        assert!(!parse_args(&args(&["clippy"])).unwrap().install);
    }

    #[test]
    fn install_covers_every_plugin_a_task_runs() {
        for task in [
            Task::Fmt { fix: false },
            Task::Clippy,
            Task::Test,
            Task::Features,
            Task::NoStd,
            Task::Coverage {
                fail_under: 87,
                lcov: true,
            },
            Task::Verify,
            Task::Ci,
        ] {
            let needs = needs(task);
            for step in plan(task) {
                if let Some(plugin) = step.plugin {
                    assert!(needs.plugins.contains(&plugin), "{task:?} {plugin}");
                    assert!(setup::pinned_version(plugin).is_some(), "{plugin}");
                }
            }
        }
    }

    #[test]
    fn ci_needs_everything() {
        let all = needs(Task::Ci);
        assert!(all.alsa);
        for c in ["rustfmt", "clippy", "llvm-tools-preview"] {
            assert!(all.components.contains(&c), "{c}");
        }
        assert_eq!(all.plugins, ["cargo-hack", "cargo-llvm-cov"]);
        assert_eq!(all.targets, [NO_STD_TARGET]);
        assert_eq!(needs(Task::Verify), Needs::default());
    }

    #[test]
    fn step_summary_fences_the_report() {
        let md = step_summary("Filename  Lines\nTOTAL  88.2%\n\n");
        assert_eq!(
            md,
            "### Coverage\n\n```\nFilename  Lines\nTOTAL  88.2%\n```\n"
        );
    }

    #[test]
    fn lint_gates_deny_warnings() {
        for task in [Task::Clippy, Task::Features] {
            let step = &plan(task)[0];
            assert!(step.args.contains(&"clippy".to_string()), "{task:?}");
            assert!(step.args.ends_with(&args(&["--", "-D", "warnings"])));
        }
    }

    #[test]
    fn feature_matrix_uses_cargo_hack() {
        let steps = plan(Task::Features);
        assert_eq!(steps.len(), 2);
        assert!(steps.iter().all(|s| s.plugin == Some("cargo-hack")));
        assert!(steps[0].args.contains(&"--feature-powerset".to_string()));
        assert!(steps[1].args.contains(&"--each-feature".to_string()));
    }

    #[test]
    fn coverage_enforces_floor_and_can_emit_lcov() {
        let step = &plan(Task::Coverage {
            fail_under: 85,
            lcov: true,
        })[0];
        assert_eq!(step.plugin, Some("cargo-llvm-cov"));
        let joined = step.args.join(" ");
        assert!(joined.contains("--fail-under-lines 85"), "{joined}");
        assert!(joined.contains(&format!("--output-path {LCOV_PATH}")));
        assert!(joined.contains("--exclude xtask"));
    }

    #[test]
    fn ci_runs_gates_in_pipeline_order() {
        let order: Vec<String> = plan(Task::Ci)
            .iter()
            .map(|s| s.args[..2].join(" "))
            .collect();
        assert_eq!(
            order,
            [
                "fmt --all",
                "clippy --workspace",
                "test --workspace",
                "hack clippy",
                "hack test",
                "build --target",
                "llvm-cov --workspace",
            ]
        );
    }

    #[test]
    fn nostd_builds_every_engine_crate_for_a_bare_metal_target() {
        let steps = plan(Task::NoStd);
        assert_eq!(steps.len(), 1);
        let args = &steps[0].args;
        assert_eq!(args[0], "build");
        let joined = args.join(" ");
        assert!(
            joined.contains(&format!("--target {NO_STD_TARGET}")),
            "{joined}"
        );
        assert!(joined.contains("--no-default-features"), "{joined}");
        for krate in NO_STD_CRATES {
            assert!(joined.contains(&format!("-p {krate}")), "{krate}");
        }
        // The OS-bound frontends never join the no_std set.
        for krate in [
            "doom-app",
            "doom-tui",
            "doom-present",
            "doom-audio",
            "doom-net",
        ] {
            assert!(!NO_STD_CRATES.contains(&krate), "{krate}");
        }
    }

    #[test]
    fn verify_has_no_cargo_steps() {
        assert_eq!(plan(Task::Verify), Vec::<Step>::new());
    }

    #[test]
    fn plugin_check_names_missing_tools() {
        let steps = [Step::plugin("cargo-definitely-not-installed-xyz", &["x"])];
        let err = check_plugins(&steps).unwrap_err().to_string();
        assert!(err.contains("cargo install --locked cargo-definitely-not-installed-xyz"));
        assert!(check_plugins(&[Step::cargo(&["fmt"])]).is_ok());
    }
}
