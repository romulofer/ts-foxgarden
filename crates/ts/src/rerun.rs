//! Running the tests of a file that failed again: the filter that names them,
//! made from the report of the run.
//!
//! The filter is the file, a line break, and one regular expression for the
//! names of its tests, in the form the file's runner matches it against. Each
//! runner writes the groups around a test into its report in its own way, and
//! none escapes the names, so where a report can be read in two ways the
//! expression takes both: a test too many is run rather than one too few.

use std::collections::HashSet;
use std::path::Path;

use fg_extension::{RunKind, TestCase};

use crate::jest_report::{FILE_FAILED, GROUP_SEPARATOR, file_name};
use crate::run::{Runner, escape_regex, package_dir, runner};
use crate::test_entry::{self, SEPARATOR};

/// What stands between the file and the expression.
const PATTERN: char = '\n';
/// What joins the names of the groups and the test in Playwright's report.
const PLAYWRIGHT_SEPARATOR: &str = " \u{203a} ";
/// The longest expression: Windows takes a command line of 8,191 characters.
/// Beyond it the whole file is run.
const LONGEST_PATTERN: usize = 6_000;

/// The file a filter of [`crate::run::test_command`] is about.
pub(crate) fn file_of(filter: &str) -> &str {
    filter.split(PATTERN).next().and_then(|first| first.split(SEPARATOR).next()).unwrap_or_default()
}

/// The regular expression of a filter [`failed_filter`] made.
pub(crate) fn pattern_of(filter: &str) -> Option<&str> {
    filter.split_once(PATTERN).map(|(_, pattern)| pattern)
}

/// The filter that runs `failed` again, tests of the run that `ran` was the
/// filter of. A run is of one file, which not every report names.
pub(crate) fn failed_filter(project_root: &Path, failed: &[&TestCase], ran: &str) -> Option<String> {
    let file = file_of(ran);
    if failed.is_empty() || file.is_empty() {
        return None;
    }
    let path = Path::new(file);
    let runner = runner(project_root, &package_dir(project_root, path), path);
    let groups = if runner == Runner::Node { groups_in(&project_root.join(path)) } else { HashSet::new() };
    let mut patterns: Vec<String> = Vec::new();
    for case in failed {
        // A file that could not be loaded has no tests to name.
        let Some(pattern) = pattern(runner, path, case, &groups) else { return Some(file.to_string()) };
        if !patterns.contains(&pattern) {
            patterns.push(pattern);
        }
    }
    let pattern = patterns.join("|");
    Some(if pattern.len() > LONGEST_PATTERN { file.to_string() } else { format!("{file}{PATTERN}{pattern}") })
}

/// What `case`'s name matches for `runner`; `None` when it stands for the file.
fn pattern(runner: Runner, file: &Path, case: &TestCase, groups: &HashSet<String>) -> Option<String> {
    let TestCase { classname, name, .. } = case;
    match runner {
        // Named `group > test`, in the file. Older versions start the name they match with a space.
        Runner::Vitest => (name != classname).then(|| format!("^\\s*{}$", joined(name, GROUP_SEPARATOR))),
        Runner::Jest if name == FILE_FAILED => None,
        // A test outside of any group is told by its file, which a group may be called too.
        Runner::Jest if *classname == file_name(&file.to_string_lossy()) => Some(format!("^(?:{}\\s)?{}$", literal(classname), literal(name))),
        Runner::Jest | Runner::Bun if classname.is_empty() => Some(format!("^\\s*{}$", literal(name))),
        Runner::Jest | Runner::Bun => Some(format!("^\\s*{}\\s{}$", joined(classname, GROUP_SEPARATOR), literal(name))),
        // Matched with the file before the name, and before it the project; tags come after.
        Runner::Playwright => Some(format!("(?:^|\\s){}\\s{}(?:$|\\s@)", literal(classname), joined(name, PLAYWRIGHT_SEPARATOR))),
        Runner::Node if classname.is_empty() && file.ends_with(name) => None,
        Runner::Node => Some(node_pattern(classname, name, groups)),
    }
}

/// Node matches a test's own name, and from 22 on also its name with those of
/// the groups around it, so a test of the same name elsewhere runs too. A test inside another test (`t.test(...)`) runs only when
/// the outer one does, whatever its own name: that one is named instead. The
/// report shows it as it does a group, so it is told by not being one of the
/// `groups` the file has.
fn node_pattern(classname: &str, name: &str, groups: &HashSet<String>) -> String {
    let within = |outer: &str, names: &[&str]| {
        let names: Vec<String> = names.iter().map(|name| literal(name)).collect();
        let outer = if outer.is_empty() { String::new() } else { format!("(?:{}\\s)?", joined(outer, GROUP_SEPARATOR)) };
        format!("^{outer}(?:{})$", names.join("|"))
    };
    if classname.is_empty() || groups.contains(classname) {
        return within(classname, &[name]);
    }
    let known = classname.rmatch_indices(GROUP_SEPARATOR).map(|(at, _)| &classname[..at]).find(|outer| groups.contains(*outer)).unwrap_or_default();
    let rest = if known.is_empty() { classname } else { &classname[known.len() + GROUP_SEPARATOR.len()..] };
    // The outer test's name may hold the separator itself.
    let mut names: Vec<&str> = rest.match_indices(GROUP_SEPARATOR).map(|(at, _)| &rest[..at]).collect();
    names.push(rest);
    within(known, &names)
}

/// The groups of the test file at `path`, each named with those around it, as
/// [`TestCase::classname`] is.
fn groups_in(path: &Path) -> HashSet<String> {
    let Ok(source) = std::fs::read_to_string(path) else { return HashSet::new() };
    let language = match path.extension().and_then(|extension| extension.to_str()) {
        Some("ts" | "mts" | "cts") => tree_sitter_typescript::LANGUAGE_TYPESCRIPT,
        Some("tsx") => tree_sitter_typescript::LANGUAGE_TSX,
        _ => tree_sitter_javascript::LANGUAGE,
    };
    let mut parser = tree_sitter::Parser::new();
    let Some(tree) = parser.set_language(&language.into()).ok().and_then(|()| parser.parse(&source, None)) else { return HashSet::new() };
    test_entry::test_targets(&tree, &source, path)
        .iter()
        .filter(|target| target.kind == RunKind::Test)
        .map(|target| target.entry_point.split(SEPARATOR).skip(1).collect::<Vec<_>>().join(GROUP_SEPARATOR))
        .collect()
}

/// `names`, which a report joins with `separator`, as an expression for the
/// same names joined by spaces, or by the separator should it be part of one.
fn joined(names: &str, separator: &str) -> String {
    let sign = literal(separator.trim());
    names.split(separator).map(literal).collect::<Vec<_>>().join(&format!("(?:\\s{sign})?\\s"))
}

/// `text` as an expression that matches it. Reading an XML attribute makes
/// every line break and tab in it a space, so a space stands for any of them.
fn literal(text: &str) -> String {
    escape_regex(text).replace(char::is_whitespace, "\\s")
}

#[cfg(test)]
#[path = "rerun_test.rs"]
mod rerun_test;
