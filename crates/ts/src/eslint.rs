//! ESLint, for the projects that are set up for it: the one installed there
//! checks the project's files, by the project's own configuration.

use std::ops::Range;
use std::path::Path;

use fg_extension::{CommandSpec, LintFinding, LintFix, Linter, ProblemSeverity, SaveEdit};
use serde_json::Value;

use crate::node_global::NodeEnv;
use crate::server::{project_program, with_node};
use crate::{JAVASCRIPT, TSX, TYPESCRIPT};

/// The languages ESLint is asked about. It knows others by plugins, but few
/// projects have them, and asking starts a `node`.
const LANGUAGES: [&str; 4] = [JAVASCRIPT, TYPESCRIPT, TSX, "svelte"];

/// What checks `file`: the project's ESLint, given the text on its standard
/// input. `None` in a project without a configuration for it, or without it.
pub(crate) fn linter(language_id: &str, project_root: &Path, file: &Path) -> Option<Linter> {
    linter_in(language_id, project_root, file, &NodeEnv::current())
}

fn linter_in(language_id: &str, project_root: &Path, file: &Path, env: &NodeEnv) -> Option<Linter> {
    if !LANGUAGES.contains(&language_id) {
        return None;
    }
    let folder = folder_to_run_in(project_root, file)?;
    let program = folder
        .ancestors()
        .take_while(|folder| folder.starts_with(project_root))
        .find_map(|folder| project_program(folder, "eslint"))?;
    let command = CommandSpec::new(program, folder)
        .args(["--format", "json", "--stdin", "--stdin-filename"])
        .arg(file.display().to_string());
    Some(Linter { name: "ESLint".to_string(), command: with_node(command, env), reads_saved_file: false, fix_all: None })
}

/// The folder ESLint has to run in to find its configuration, which `file` has
/// one of. A flat one is looked for from the current folder up; the older kind
/// is found from the file, and its plugins from the package it belongs to.
fn folder_to_run_in<'a>(project_root: &Path, file: &'a Path) -> Option<&'a Path> {
    let folders = || file.ancestors().skip(1).take_while(|folder| folder.starts_with(project_root));
    let holds = |folder: &Path, prefix: &str| {
        std::fs::read_dir(folder).is_ok_and(|entries| entries.flatten().any(|entry| entry.file_name().to_string_lossy().starts_with(prefix)))
    };
    if let Some(folder) = folders().find(|folder| holds(folder, "eslint.config.")) {
        return Some(folder);
    }
    let configured = folders().find(|folder| holds(folder, ".eslintrc") || is_configured_in(&folder.join("package.json")))?;
    let mut from_there_up = configured.ancestors().take_while(|folder| folder.starts_with(project_root));
    from_there_up.find(|folder| folder.join("package.json").is_file()).or(Some(configured))
}

fn is_configured_in(manifest: &Path) -> bool {
    let package = std::fs::read_to_string(manifest).ok().and_then(|text| serde_json::from_str::<Value>(&text).ok());
    package.is_some_and(|package| package.get("eslintConfig").is_some())
}

/// Whether ESLint reads its configuration from `file`.
pub(crate) fn is_config(file: &Path) -> bool {
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    ["eslint.config.", ".eslintrc", ".eslintignore"].iter().any(|start| name.starts_with(start))
}

/// Reads the report ESLint wrote about `source`. Where there is none, what it
/// says is wrong.
pub(crate) fn findings(source: &str, stdout: &str, stderr: &str) -> Result<Vec<LintFinding>, String> {
    let Ok(report) = serde_json::from_str::<Value>(stdout.trim()) else { return Err(first_problem(stderr)) };
    let positions = Positions::of(source);
    let messages = report[0]["messages"].as_array().into_iter().flatten();
    Ok(messages.filter_map(|message| finding(message, &positions)).collect())
}

fn finding(message: &Value, positions: &Positions) -> Option<LintFinding> {
    let number = |name: &str| message[name].as_u64().and_then(|number| usize::try_from(number).ok());
    // One without a line is about the file: that ESLint is told to ignore it.
    let start = positions.byte_at(number("line")?, number("column").unwrap_or(1));
    let end = number("endLine").map_or(start, |line| positions.byte_at(line, number("endColumn").unwrap_or(1)));
    let text = message["message"].as_str()?.to_string();
    let is_syntax = message["fatal"].as_bool() == Some(true);
    // The parser a file goes to by default knows no types and no markup, so
    // that a file the project does not check would be full of errors, and the
    // editor finds the real ones. That a file is in none of the project's
    // `tsconfig.json` files is said the same way.
    if is_syntax && !text.contains("project") {
        return None;
    }
    let automatic = message.get("fix").and_then(|fix| edit(fix, positions));
    let automatic = automatic.map(|edit| LintFix { title: None, edits: vec![edit], is_automatic: true });
    let suggested = message["suggestions"].as_array().into_iter().flatten().filter_map(|suggestion| {
        let title = suggestion["desc"].as_str().map(str::to_string);
        Some(LintFix { title, edits: vec![edit(&suggestion["fix"], positions)?], is_automatic: false })
    });
    Some(LintFinding {
        range: start..end.max(start),
        severity: if message["severity"].as_u64() == Some(2) { ProblemSeverity::Error } else { ProblemSeverity::Warning },
        message: text,
        rule: message["ruleId"].as_str().map(str::to_string),
        is_syntax: false,
        fixes: automatic.into_iter().chain(suggested).collect(),
    })
}

fn edit(fix: &Value, positions: &Positions) -> Option<SaveEdit> {
    let Range { start, end } = positions.bytes(fix["range"][0].as_u64()?, fix["range"][1].as_u64()?)?;
    Some(SaveEdit { start, end, text: fix["text"].as_str()?.to_string() })
}

/// The line of what ESLint wrote to its standard error that says what is wrong,
/// past its greeting (`Oops! Something went wrong! :(`, `ESLint: 9.1.0`).
fn first_problem(stderr: &str) -> String {
    let mut lines = stderr.lines().map(str::trim).filter(|line| !line.is_empty());
    let line = lines.find(|line| !line.starts_with("Oops!") && !line.starts_with("ESLint: "));
    line.unwrap_or("it gave no report").to_string()
}

/// Where ESLint's positions are in a text's bytes. It counts as JavaScript does,
/// in UTF-16, and leaves out a byte order mark.
struct Positions {
    /// The byte each UTF-16 unit is at, and where the text ends.
    bytes: Vec<usize>,
    /// The unit each line starts at.
    lines: Vec<usize>,
}

impl Positions {
    fn of(source: &str) -> Self {
        let text = source.strip_prefix('\u{feff}').unwrap_or(source);
        let skipped = source.len() - text.len();
        let mut bytes = Vec::with_capacity(text.len() + 1);
        let mut lines = vec![0];
        let mut chars = text.char_indices().peekable();
        while let Some((at, c)) = chars.next() {
            bytes.extend(std::iter::repeat_n(skipped + at, c.len_utf16()));
            let is_crlf = c == '\r' && chars.peek().is_some_and(|(_, next)| *next == '\n');
            if matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}') && !is_crlf {
                lines.push(bytes.len());
            }
        }
        bytes.push(source.len());
        Self { bytes, lines }
    }

    /// Both are counted from 1. One past the text is its end.
    fn byte_at(&self, line: usize, column: usize) -> usize {
        let unit = self.lines.get(line.saturating_sub(1)).map_or(usize::MAX, |start| start.saturating_add(column.saturating_sub(1)));
        self.bytes[unit.min(self.bytes.len() - 1)]
    }

    fn bytes(&self, start: u64, end: u64) -> Option<Range<usize>> {
        let byte = |unit: u64| self.bytes.get(usize::try_from(unit).ok()?).copied();
        Some(byte(start)?..byte(end)?)
    }
}

#[cfg(test)]
#[path = "eslint_test.rs"]
mod eslint_test;
