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
//! cargo xtask coverage [--fail-under PCT] [--lcov]
//!                                  llvm-cov line coverage with a floor
//! cargo xtask verify [--install]  Verus proofs (--install fetches the pinned
//!                                  release into target/verus first)
//! cargo xtask ci                   all of the above, in pipeline order
//! ```

use std::path::Path;
use std::process::ExitCode;

use smop::anyhow::{anyhow, bail};
use smop::{Context, Result, path, sh};

mod verus;

/// Minimum workspace line coverage (percent) the `coverage` gate enforces.
///
/// The baseline measured when this gate was added was 88.2% of lines; the
/// floor sits just under it so coverage can only go up. Raise it as tests land.
const COVERAGE_FLOOR: u8 = 87;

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
    /// cargo-llvm-cov line coverage, failing below `fail_under` percent.
    Coverage { fail_under: u8, lcov: bool },
    /// Verus over every `crates/*/src/proofs.rs` (see [`verus`]).
    Verify { install: bool },
    /// Every gate in pipeline order.
    Ci,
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

const USAGE: &str = "usage: cargo xtask <fmt [--fix] | clippy | test | features | \
                     coverage [--fail-under PCT] [--lcov] | verify [--install] | ci>";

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
    let task = parse_args(&args)?;
    let root = path::workspace_root()?;

    match task {
        Task::Verify { install } => verus::verify(&root, install),
        Task::Ci => {
            run_steps(&root, plan(Task::Ci))?;
            verus::verify(&root, true)
        }
        _ => run_steps(&root, plan(task)),
    }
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
fn parse_args(args: &[String]) -> Result<Task> {
    let mut it = args.iter().map(String::as_str);
    let name = it.next().ok_or_else(|| anyhow!("no task given\n{USAGE}"))?;
    let rest: Vec<&str> = it.collect();

    let task = match name {
        "fmt" => Task::Fmt {
            fix: take_flag(&rest, "--fix")?,
        },
        "clippy" => Task::Clippy,
        "test" => Task::Test,
        "features" => Task::Features,
        "coverage" => parse_coverage(&rest)?,
        "verify" => Task::Verify {
            install: take_flag(&rest, "--install")?,
        },
        "ci" => Task::Ci,
        "-h" | "--help" | "help" => bail!("{USAGE}"),
        other => bail!("unknown task {other:?}\n{USAGE}"),
    };
    if !matches!(
        task,
        Task::Fmt { .. } | Task::Coverage { .. } | Task::Verify { .. }
    ) && !rest.is_empty()
    {
        bail!("task {name:?} takes no arguments, got {rest:?}\n{USAGE}");
    }
    Ok(task)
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
        Task::Verify { .. } => Vec::new(),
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
        parse_args(&args(list))
    }

    #[test]
    fn parses_every_task() {
        assert_eq!(parse(&["fmt"]).unwrap(), Task::Fmt { fix: false });
        assert_eq!(parse(&["fmt", "--fix"]).unwrap(), Task::Fmt { fix: true });
        assert_eq!(parse(&["clippy"]).unwrap(), Task::Clippy);
        assert_eq!(parse(&["test"]).unwrap(), Task::Test);
        assert_eq!(parse(&["features"]).unwrap(), Task::Features);
        assert_eq!(parse(&["ci"]).unwrap(), Task::Ci);
        assert_eq!(parse(&["verify"]).unwrap(), Task::Verify { install: false });
        assert_eq!(
            parse(&["verify", "--install"]).unwrap(),
            Task::Verify { install: true }
        );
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
                "llvm-cov --workspace",
            ]
        );
    }

    #[test]
    fn verify_has_no_cargo_steps() {
        assert_eq!(plan(Task::Verify { install: true }), Vec::<Step>::new());
    }

    #[test]
    fn plugin_check_names_missing_tools() {
        let steps = [Step::plugin("cargo-definitely-not-installed-xyz", &["x"])];
        let err = check_plugins(&steps).unwrap_err().to_string();
        assert!(err.contains("cargo install --locked cargo-definitely-not-installed-xyz"));
        assert!(check_plugins(&[Step::cargo(&["fmt"])]).is_ok());
    }
}
