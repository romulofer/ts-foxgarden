//! The report a test run leaves, where it goes, and where a failure in it points.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

use fg_extension::{TestCase, TestFailureLocation};

use crate::run::{Runner, runner};
use crate::{jest_report, junit};

/// The file a test run is asked to write its report to: one per project, in
/// the system's temporary directory, so a run leaves nothing in the project
/// for version control to show. Jest writes JSON; the others JUnit XML.
pub(crate) fn report_path(project_root: &Path, runner: Runner) -> PathBuf {
    let mut hasher = DefaultHasher::new();
    project_root.hash(&mut hasher);
    let extension = if runner == Runner::Jest { "json" } else { "xml" };
    std::env::temp_dir().join(format!("foxgarden-js-{:016x}.{extension}", hasher.finish()))
}

/// The test cases of the last run's report, or none when the run wrote no
/// report (the runner missing, or too old for the reporter) or an unreadable one.
pub(crate) fn results(project_root: &Path) -> Vec<TestCase> {
    let runner = runner(project_root);
    let Ok(text) = std::fs::read_to_string(report_path(project_root, runner)) else { return Vec::new() };
    let parsed = if runner == Runner::Jest { jest_report::parse(&text) } else { junit::parse(&text) };
    parsed.unwrap_or_default()
}

/// Where `case` failed: the first frame of its stack that points into a script
/// of the project, outside `node_modules`. A frame is `path:line:column` (or
/// `path:line`), bare or in parentheses, the path absolute or relative to the
/// project.
pub(crate) fn failure_location(project_root: &Path, case: &TestCase) -> Option<TestFailureLocation> {
    let detail = jest_report::strip_ansi(case.detail.as_deref()?);
    detail.lines().flat_map(|line| line.split(|c: char| c.is_whitespace() || matches!(c, '(' | ')'))).find_map(|token| frame(project_root, token))
}

fn frame(project_root: &Path, token: &str) -> Option<TestFailureLocation> {
    let token = token.strip_prefix("file://").unwrap_or(token).trim_end_matches([',', ';']);
    let (path, line) = split_frame(token)?;
    let line = line.parse::<usize>().ok().filter(|&line| line > 0)?;
    const SCRIPTS: [&str; 8] = [".js", ".mjs", ".cjs", ".jsx", ".ts", ".mts", ".cts", ".tsx"];
    SCRIPTS.iter().any(|extension| path.ends_with(extension)).then_some(())?;
    let path = project_root.join(path);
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
