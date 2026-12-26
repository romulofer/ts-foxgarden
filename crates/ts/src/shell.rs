//! Shell scripts, as an extension of its own: the language is one of the editor's
//! common file types, and the server is an npm package like those of `server`.
//!
//! A `shell` build tool with nothing to compile runs a script with the shell its
//! `#!` line names, with a run marker on that line. A file without one is most
//! often there to be read by others (`source`), so it has no marker, but Run File
//! runs it too.

use std::path::{Path, PathBuf};

use fg_extension::{
    BuildProblem, BuildToolContribution, CURRENT_SCHEMA_VERSION, Capability, CommandSpec, Contributions, Extension, ExtensionManifest,
    ProblemSeverity, ResolvedServerStart, RunKind, RunSpec, RunTarget, ServerStartContext, interpreter_of_file, script_interpreter,
};

use crate::node_global::NodeEnv;
use crate::{npm_install, server};

const SHELL: &str = "shellscript";
const SHELL_TOOL: &str = "shell";

const SHELLS: [&str; 7] = ["sh", "bash", "zsh", "ksh", "mksh", "dash", "ash"];

pub struct ShellExtension;

impl Extension for ShellExtension {
    fn manifest(&self) -> ExtensionManifest {
        ExtensionManifest {
            id: "shell".to_string(),
            name: "Shell scripts".to_string(),
            version: env!("CARGO_PKG_VERSION").to_string(),
            schema_version: CURRENT_SCHEMA_VERSION,
        }
    }

    fn capabilities(&self) -> Vec<Capability> {
        vec![Capability::ProcessExec, Capability::DownloadFile]
    }

    fn contributions(&self) -> Contributions {
        Contributions {
            build_tools: vec![BuildToolContribution {
                id: SHELL_TOOL.to_string(),
                display_name: "Shell".to_string(),
                // No project is one of scripts alone.
                marker_files: Vec::new(),
            }],
            language_servers: vec![server::shell_contribution()],
            ..Contributions::default()
        }
    }

    fn check_server_prerequisites(&self, server_id: &str) -> Result<(), String> {
        server::check_prerequisites(server_id)
    }

    fn server_install_commands(&self, _server_id: &str, folder: &Path) -> Result<Vec<CommandSpec>, String> {
        Ok(vec![npm_install::command(folder, &NodeEnv::current())])
    }

    fn resolve_server_start(&self, server_id: &str, context: &ServerStartContext) -> Option<Result<ResolvedServerStart, String>> {
        server::resolve(server_id, context).map(Ok)
    }

    /// Most projects have a script or two, which are colored and run without.
    fn is_server_optional(&self, _server_id: &str) -> bool {
        true
    }

    /// The variables of an `.env` file are for others to use.
    fn is_spurious_server_diagnostic(&self, _project_root: &Path, file: &Path, _code: &str, _message: &str) -> bool {
        let name = file.file_name().unwrap_or_default().to_string_lossy();
        name.starts_with(".env") || name.ends_with(".env")
    }

    fn run_targets(&self, language_id: &str, _tree: &tree_sitter::Tree, source: &str, file: &Path) -> Vec<RunTarget> {
        if language_id != SHELL || !script_interpreter(source).is_some_and(is_shell) {
            return Vec::new();
        }
        vec![RunTarget {
            line: 0,
            kind: RunKind::Main,
            entry_point: file.display().to_string(),
            label: file.file_name().unwrap_or_default().to_string_lossy().into_owned(),
        }]
    }

    fn run_tool(&self, _project_root: &Path, entry_point: &str) -> Option<String> {
        let file = Path::new(entry_point);
        let is_script = match file.extension() {
            Some(extension) => ["sh", "bash", "zsh", "ksh"].iter().any(|shell| extension == *shell),
            None => interpreter_of_file(file).is_some_and(|name| is_shell(&name)),
        };
        is_script.then(|| SHELL_TOOL.to_string())
    }

    fn run_command(&self, tool_id: &str, project_root: &Path, run: &RunSpec) -> Option<Result<CommandSpec, String>> {
        (tool_id == SHELL_TOOL).then(|| Ok(command(project_root, run)))
    }

    fn parse_build_output_line(&self, tool_id: &str, line: &str) -> Option<BuildProblem> {
        (tool_id == SHELL_TOOL).then(|| parse_error_line(line)).flatten()
    }
}

fn is_shell(name: &str) -> bool {
    SHELLS.contains(&name)
}

/// The process that runs `run.entry_point`, the path of a script: as the system
/// would, but the file need not be marked as a program.
fn command(project_root: &Path, run: &RunSpec) -> CommandSpec {
    let cwd = run.working_dir.clone().unwrap_or_else(|| project_root.to_path_buf());
    let (shell, arguments) = shell_of(Path::new(&run.entry_point));
    let mut spec = CommandSpec::new(shell, cwd)
        .args(arguments)
        .args(run.vm_arguments())
        .arg(run.entry_point.clone())
        .args(run.program_arguments());
    for (key, value) in &run.env {
        spec = spec.env(key.clone(), value.clone());
    }
    spec
}

/// The program that runs `script`, and what it is given before it: what the
/// `#!` line says, else the shell the extension names.
fn shell_of(script: &Path) -> (PathBuf, Vec<String>) {
    let source = std::fs::read(script).map(|bytes| String::from_utf8_lossy(&bytes).into_owned()).unwrap_or_default();
    let Some(name) = script_interpreter(&source).filter(|name| is_shell(name)) else {
        let extension = script.extension().and_then(|extension| extension.to_str()).filter(|name| is_shell(name) && *name != "sh");
        return (PathBuf::from(extension.unwrap_or("bash")), Vec::new());
    };
    let line = source.trim_start_matches('\u{feff}').lines().next().unwrap_or_default().trim_start_matches("#!").trim();
    let (program, argument) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
    // On Windows, and where the shell is in another place, by its name.
    if cfg!(windows) || !Path::new(program).is_file() {
        return (PathBuf::from(name), Vec::new());
    }
    // The system hands on all that follows the program as one.
    let argument = argument.trim();
    (PathBuf::from(program), if argument.is_empty() { Vec::new() } else { vec![argument.to_string()] })
}

/// An error a shell prints, with the script as it was started:
/// `/p/a.sh: line 3: foo: command not found` (Bash, `line` in the user's
/// language), `/p/a.sh: 3: foo: not found` (dash), `/p/a.zsh:3: command not
/// found: foo` (zsh), `/p/a.ksh[3]: foo: not found` (ksh).
fn parse_error_line(line: &str) -> Option<BuildProblem> {
    // The end of `C:` is no end of the path.
    let start = if line.get(1..3) == Some(":\\") { 2 } else { 0 };
    let end = start + line[start..].find([':', '['])?;
    let (path, rest) = line.split_at(end);
    let path = Path::new(path);
    if !path.is_absolute() {
        return None;
    }
    let (number, message) = match rest.strip_prefix('[') {
        Some(rest) => rest.split_once("]: ")?,
        None => rest[1..].split_once(": ").filter(|(number, _)| !number.is_empty())?,
    };
    let number = number.trim().rsplit(' ').next()?;
    // Bash repeats the line of a syntax error in an error of its own: `` `fi' ``.
    let is_repeated = message.starts_with('`');
    let problem = BuildProblem {
        path: path.to_path_buf(),
        line: number.parse().ok()?,
        column: 1,
        severity: ProblemSeverity::Error,
        message: message.to_string(),
    };
    (!is_repeated).then_some(problem)
}

#[cfg(test)]
#[path = "shell_test.rs"]
mod shell_test;
