//! Type-checking the whole project with its own `tsc`, as the analyzer
//! "TypeScript": the language servers report the open files alone, and TypeScript
//! 7's refuses to be asked for more.

use std::path::{Path, PathBuf};

use fg_extension::{AnalyzerContribution, AnalyzerFinding, AnalyzerInput, AnalyzerRun, CommandSpec, ProblemSeverity, strip_json_comments};
use serde_json::Value;

use crate::node_global::NodeEnv;
use crate::server::{project_program, with_node};
use crate::workspaces;

pub(crate) const TSC: &str = "tsc";

pub(crate) fn contribution() -> AnalyzerContribution {
    AnalyzerContribution {
        id: TSC.to_string(),
        display_name: "TypeScript".to_string(),
        input: AnalyzerInput::Sources,
        config_label: None,
        install: None,
    }
}

/// The compiler the project, or one of its packages, has installed.
pub(crate) fn program(project_root: &Path) -> Option<PathBuf> {
    project_program(project_root, TSC).or_else(|| workspaces::members(project_root).iter().find_map(|member| project_program(member, TSC)))
}

/// `Extension::run_analyzer`: checks the project's configuration, or that of each
/// of its packages where there is none at its root.
pub(crate) fn run(run: &AnalyzerRun) -> Result<Vec<AnalyzerFinding>, String> {
    let is_configured = |folder: &PathBuf| folder.join("tsconfig.json").is_file();
    let mut folders = vec![run.project_root.clone()];
    if !is_configured(&run.project_root) {
        folders = workspaces::members(&run.project_root).into_iter().filter(is_configured).collect();
    }
    if folders.is_empty() {
        return Err("no tsconfig.json in the project".to_string());
    }
    let mut findings: Vec<AnalyzerFinding> = Vec::new();
    for folder in folders {
        let output = command(&run.binary, &folder).to_command().output().map_err(|error| format!("{}: {error}", run.binary.display()))?;
        let printed = String::from_utf8_lossy(&output.stdout);
        let found: Vec<AnalyzerFinding> = printed.lines().filter_map(|line| finding(line, &folder)).collect();
        if found.is_empty() && !output.status.success() {
            let said = if printed.trim().is_empty() { String::from_utf8_lossy(&output.stderr).into_owned() } else { printed.into_owned() };
            return Err(said.lines().find(|line| !line.trim().is_empty()).unwrap_or("it failed and said nothing").to_string());
        }
        // Packages that import one another check the same files.
        findings.extend(found.into_iter().filter(|finding| !findings.contains(finding)).collect::<Vec<_>>());
    }
    Ok(findings)
}

/// One that only refers to others (Vite's) has nothing to check without `-b`,
/// which has to write down what it built: not beside the project's own.
fn command(program: &Path, folder: &Path) -> CommandSpec {
    let command = CommandSpec::new(program.display().to_string(), folder.to_path_buf());
    let command = if refers_to_others(folder) { command.arg("-b") } else { command };
    with_node(command.args(["--noEmit", "--pretty", "false"]), &NodeEnv::current())
}

fn refers_to_others(folder: &Path) -> bool {
    let read = || {
        let text = std::fs::read_to_string(folder.join("tsconfig.json")).ok()?;
        let config: Value = serde_json::from_str(&strip_json_comments(&text)).ok()?;
        let has_no_files = config.get("files").and_then(Value::as_array).is_some_and(Vec::is_empty);
        Some(has_no_files && config.get("include").is_none() && config.get("references").is_some())
    };
    read().unwrap_or(false)
}

/// `src/a.ts(3,14): error TS2322: Type ...`
fn finding(line: &str, folder: &Path) -> Option<AnalyzerFinding> {
    let (place, told) = [("error", "): error "), ("warning", "): warning ")].iter().find_map(|(kind, mark)| {
        let (place, message) = line.split_once(mark)?;
        Some((place, (*kind, message)))
    })?;
    let (file, position) = place.rsplit_once('(')?;
    let (line, column) = position.split_once(',')?;
    Some(AnalyzerFinding {
        file: folder.join(file),
        line: line.parse().ok()?,
        column: column.parse().ok(),
        end: None,
        severity: if told.0 == "error" { ProblemSeverity::Error } else { ProblemSeverity::Warning },
        message: told.1.to_string(),
    })
}

#[cfg(test)]
#[path = "compiler_test.rs"]
mod compiler_test;
