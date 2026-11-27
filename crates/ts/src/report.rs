//! The report a test run leaves, where it goes, and where a failure in it points.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

use fg_extension::{TestCase, TestFailureLocation};

use crate::run::Runner;
use crate::{jest_report, junit, workspaces};

/// The file a test run is asked to write its report to: one per project, in
/// the system's temporary directory, so a run leaves nothing in the project
/// for version control to show. Jest writes JSON; the others JUnit XML.
pub(crate) fn report_path(project_root: &Path, runner: Runner) -> PathBuf {
    let mut hasher = DefaultHasher::new();
    project_root.hash(&mut hasher);
    let extension = if runner == Runner::Jest { "json" } else { "xml" };
    std::env::temp_dir().join(format!("foxgarden-js-{:016x}.{extension}", hasher.finish()))
}

/// Removes the reports earlier runs left, so the next run's is the only one.
pub(crate) fn remove_reports(project_root: &Path) {
    for runner in [Runner::Node, Runner::Jest] {
        let _ = std::fs::remove_file(report_path(project_root, runner));
    }
}

/// The test cases of the last run's report, or none when the run wrote no
/// report (the runner missing, or too old for the reporter) or an unreadable one.
/// Which runner wrote it does not matter: a run removes every earlier report
/// (see [`remove_reports`]), and JUnit and Jest's JSON have their own paths.
pub(crate) fn results(project_root: &Path) -> Vec<TestCase> {
    let read = |runner| std::fs::read_to_string(report_path(project_root, runner)).ok();
    let parsed = match read(Runner::Node) {
        Some(xml) => junit::parse(&xml),
        None => read(Runner::Jest).map(|json| jest_report::parse(&json)).unwrap_or(Ok(Vec::new())),
    };
    parsed.unwrap_or_default()
}

/// Where `case` failed: the first frame of its stack that points into a script
/// of the project, outside `node_modules`. A frame is `path:line:column` (or
/// `path:line`), bare or in parentheses, the path absolute or relative to the
/// project or, for a run in a workspace member, to that member. Playwright heads a failure with the test's title, `file:line:column
/// › group › test`, which points at the test rather than where it failed, so a
/// line with its ` › ` is passed over.
pub(crate) fn failure_location(project_root: &Path, case: &TestCase) -> Option<TestFailureLocation> {
    let detail = jest_report::strip_ansi(case.detail.as_deref()?);
    // Read only when a frame is not under the root, so most failures never walk the workspace.
    let mut members: Option<Vec<PathBuf>> = None;
    detail
        .lines()
        .filter(|line| !line.contains(" \u{203a} "))
        .flat_map(|line| line.split(|c: char| c.is_whitespace() || matches!(c, '(' | ')')))
        .filter_map(script_frame)
        .find_map(|(path, line)| {
            located(project_root, path, line).or_else(|| {
                let members = members.get_or_insert_with(|| workspaces::members(project_root));
                members.iter().find_map(|member| located(member, path, line))
            })
        })
}

/// `token` as the path and line of a frame in a script, when it is one.
fn script_frame(token: &str) -> Option<(&str, usize)> {
    let token = token.strip_prefix("file://").unwrap_or(token).trim_end_matches([',', ';']);
    let (path, line) = split_frame(token)?;
    let line = line.parse::<usize>().ok().filter(|&line| line > 0)?;
    const SCRIPTS: [&str; 8] = [".js", ".mjs", ".cjs", ".jsx", ".ts", ".mts", ".cts", ".tsx"];
    SCRIPTS.iter().any(|extension| path.ends_with(extension)).then_some((path, line))
}

/// The frame at `path` (absolute, or relative to `root`) and `line`, when it
/// is a file outside `node_modules`.
fn located(root: &Path, path: &str, line: usize) -> Option<TestFailureLocation> {
    let path = root.join(path);
    let inside_dependency = path.components().any(|part| part.as_os_str() == "node_modules");
    (!inside_dependency && path.is_file()).then_some(TestFailureLocation { path, line })
}

/// `path:line:column` or `path:line` as its path and line.
fn split_frame(token: &str) -> Option<(&str, &str)> {
    let (rest, last) = token.rsplit_once(':')?;
    last.parse::<usize>().ok()?;
    match rest.rsplit_once(':') {
        Some((path, line)) if line.parse::<usize>().is_ok() => Some((path, line)),
        _ => Some((rest, last)),
    }
}

#[cfg(test)]
#[path = "report_test.rs"]
mod report_test;
