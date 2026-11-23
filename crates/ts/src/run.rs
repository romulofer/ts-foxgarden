//! Running a script: the `node` a project asks for, and the process that
//! launches the file with it.
//!
//! There is nothing to compile, so a run starts the file at once. TypeScript
//! files run too, on Node's own type stripping (on by default from 22.18), or on
//! Bun's, which a project that uses Bun runs its files with.

use std::path::Path;

use fg_extension::{CommandSpec, RunSpec};

use crate::report::report_path;
use crate::scripts;
use crate::test_entry::SEPARATOR;

/// The process that runs `run.entry_point`, a path to the file, with `node`
/// from the path (`bun` for a project whose package manager is Bun). Output is not buffered by Node when it is a pipe, so the
/// run panel sees it as it happens.
pub(crate) fn command(project_root: &Path, run: &RunSpec) -> CommandSpec {
    let cwd = run.working_dir.clone().unwrap_or_else(|| project_root.to_path_buf());
    let mut spec = CommandSpec::new(runtime(project_root), cwd)
        .args(run.vm_args.split_whitespace())
        .arg(run.entry_point.clone())
        .args(run.program_args.split_whitespace());
    for (key, value) in &run.env {
        spec = spec.env(key.clone(), value.clone());
    }
    spec
}

/// What runs a project's tests.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Runner {
    Vitest,
    Jest,
    Bun,
    /// Node's own (`node --test`), when the project names no other.
    Node,
}

/// The test runner the project at `project_root` declares in its dependencies,
/// else Bun's when it is a Bun project, else Node's own.
pub(crate) fn runner(project_root: &Path) -> Runner {
    let declared = |name: &str| {
        let text = std::fs::read_to_string(project_root.join("package.json")).ok()?;
        let package: serde_json::Value = serde_json::from_str(&text).ok()?;
        ["dependencies", "devDependencies"].iter().find_map(|section| package.get(section)?.get(name)).map(|_| ())
    };
    if declared("vitest").is_some() {
        Runner::Vitest
    } else if declared("jest").is_some() {
        Runner::Jest
    } else if scripts::package_manager(project_root) == "bun" {
        Runner::Bun
    } else {
        Runner::Node
    }
}

/// The process that runs the tests `filter` names: `<file>` alone for the
/// whole file, or `<file>::<group>::<test>` for a group or one test, the entry
/// point of a test marker. It also writes the run's report (see `report`),
/// which a report left by an earlier run does not outlive.
pub(crate) fn test_command(project_root: &Path, filter: &str) -> CommandSpec {
    let report = report_path(project_root, runner(project_root));
    let _ = std::fs::remove_file(&report);
    with_report(project_root, filter, &report)
}

fn with_report(project_root: &Path, filter: &str, report: &Path) -> CommandSpec {
    let report = report.display().to_string();
    let mut parts = filter.split(SEPARATOR);
    let file = parts.next().unwrap_or_default().to_string();
    let names: Vec<&str> = parts.collect();
    let cwd = project_root.to_path_buf();
    let runner = runner(project_root);
    match runner {
        Runner::Vitest | Runner::Jest => {
            let name = if runner == Runner::Vitest { "vitest" } else { "jest" };
            let mut spec = local_binary(project_root, name);
            if runner == Runner::Vitest {
                spec = spec.arg("run");
            }
            spec = spec.arg(file);
            if !names.is_empty() {
                // Both match the pattern against the names of the groups and the test, joined by spaces.
                spec = spec.args(["-t".to_string(), escape_regex(&names.join(" "))]);
            }
            // The console keeps its own reporter; the report is written beside it.
            if runner == Runner::Vitest {
                spec.args(["--reporter=default".to_string(), "--reporter=junit".to_string(), format!("--outputFile.junit={report}")])
            } else {
                spec.args(["--json".to_string(), format!("--outputFile={report}")])
            }
        }
        Runner::Bun => {
            let mut spec = CommandSpec::new(scripts::program("bun"), cwd).args(["test"]).arg(file);
            if !names.is_empty() {
                spec = spec.args(["-t".to_string(), escape_regex(&names.join(" "))]);
            }
            spec.args(["--reporter=junit".to_string(), format!("--reporter-outfile={report}")])
        }
        Runner::Node => {
            let mut spec = CommandSpec::new(if cfg!(windows) { "node.exe" } else { "node" }, cwd).arg("--test");
            // `node --test` matches a name against the test's own, and runs a group's tests when the group matches.
            if let Some(name) = names.last() {
                spec = spec.arg(format!("--test-name-pattern={}", escape_regex(name)));
            }
            spec.args([
                "--test-reporter=spec".to_string(),
                "--test-reporter-destination=stdout".to_string(),
                "--test-reporter=junit".to_string(),
                format!("--test-reporter-destination={report}"),
            ])
            .arg(file)
        }
    }
}

/// The project's own `node_modules/.bin/<name>` when it has one, else `npx`
/// without installing anything.
fn local_binary(project_root: &Path, name: &str) -> CommandSpec {
    let bin = project_root.join("node_modules").join(".bin").join(if cfg!(windows) { format!("{name}.cmd") } else { name.to_string() });
    if bin.is_file() {
        CommandSpec::new(bin, project_root.to_path_buf())
    } else {
        CommandSpec::new(scripts::program("npx"), project_root.to_path_buf()).args(["--no-install", name])
    }
}

/// `text` as a regular expression that matches exactly itself.
fn escape_regex(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        if "\\.^$*+?()[]{}|/".contains(ch) {
            out.push('\\');
        }
        out.push(ch);
    }
    out
}

fn runtime(project_root: &Path) -> String {
    if scripts::package_manager(project_root) == "bun" {
        scripts::program("bun")
    } else if cfg!(windows) {
        "node.exe".to_string()
    } else {
        "node".to_string()
    }
}

#[cfg(test)]
#[path = "run_test.rs"]
mod run_test;
