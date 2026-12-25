//! Reading the JSON report Jest writes with `--json --outputFile`: Jest has no
//! JUnit reporter of its own.
//!
//! `testResults` has one entry per test file, each with the `assertionResults`
//! of its tests. A file that could not run at all (a syntax error, a missing
//! import) has none and carries `message` instead.

use fg_extension::{TestCase, TestOutcome};
use serde_json::Value;

/// The name of the case that stands for a file that could not run at all.
pub(crate) const FILE_FAILED: &str = "(the file could not run)";
/// What joins the names of the groups in a case's `classname`.
pub(crate) const GROUP_SEPARATOR: &str = " > ";

/// Parses one report. Pure.
pub(crate) fn parse(json: &str) -> Result<Vec<TestCase>, String> {
    let report: Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let files = report.get("testResults").and_then(Value::as_array).ok_or("no testResults")?;
    let mut cases = Vec::new();
    for file in files {
        let name = file.get("name").and_then(Value::as_str).unwrap_or_default();
        let tests = file.get("assertionResults").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
        if tests.is_empty() && file.get("status").and_then(Value::as_str) == Some("failed") {
            let message = file.get("message").and_then(Value::as_str).unwrap_or_default();
            cases.push(TestCase {
                classname: file_name(name),
                name: FILE_FAILED.to_string(),
                outcome: TestOutcome::Errored,
                detail: Some(strip_ansi(message)),
            });
            continue;
        }
        cases.extend(tests.iter().map(|test| case(name, test)));
    }
    Ok(cases)
}

fn case(file: &str, test: &Value) -> TestCase {
    let groups: Vec<&str> = test.get("ancestorTitles").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
    let outcome = match test.get("status").and_then(Value::as_str) {
        Some("passed") => TestOutcome::Passed,
        Some("failed") => TestOutcome::Failed,
        _ => TestOutcome::Skipped,
    };
    let detail = (outcome == TestOutcome::Failed).then(|| {
        let messages = test.get("failureMessages").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_str).collect::<Vec<_>>()).unwrap_or_default();
        strip_ansi(&messages.join("\n"))
    });
    TestCase {
        classname: if groups.is_empty() { file_name(file) } else { groups.join(GROUP_SEPARATOR) },
        name: test.get("title").and_then(Value::as_str).unwrap_or_default().to_string(),
        outcome,
        detail,
    }
}

pub(crate) fn file_name(path: &str) -> String {
    path.rsplit(['/', '\\']).next().unwrap_or(path).to_string()
}

/// `text` without the colour codes Jest puts in its messages (`ESC [ ... m`).
pub(crate) fn strip_ansi(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\u{1b}' && chars.peek() == Some(&'[') {
            for next in chars.by_ref() {
                if next.is_ascii_alphabetic() {
                    break;
                }
            }
        } else {
            out.push(ch);
        }
    }
    out
}

#[cfg(test)]
#[path = "jest_report_test.rs"]
mod jest_report_test;
