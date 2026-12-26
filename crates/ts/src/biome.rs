//! Biome, for the projects that are set up for it: the one installed there
//! formats the project's files and checks them, by its own configuration.

use std::ops::Range;
use std::path::{Path, PathBuf};

use fg_extension::{CommandSpec, LintFinding, LintFix, Linter, ProblemSeverity, SaveEdit, strip_json_comments};
use serde_json::Value;

use crate::node_global::{self, NodeEnv};
use crate::server::{project_program, with_node};
use crate::{CSS, HTML, JAVASCRIPT, SCSS, TSX, TYPESCRIPT};

pub(crate) const NAME: &str = "Biome";

/// The languages Biome knows, those of other extensions among them, each with
/// the part of the configuration that is about it.
const LANGUAGES: [(&str, &str); 10] = [
    (JAVASCRIPT, "javascript"),
    (TYPESCRIPT, "javascript"),
    (TSX, "javascript"),
    (CSS, "css"),
    (SCSS, "css"),
    ("json", "json"),
    ("jsonc", "json"),
    ("yaml", "yaml"),
    (HTML, "html"),
    ("svelte", "html"),
];

const CONFIG_FILES: [&str; 4] = ["biome.json", "biome.jsonc", ".biome.json", ".biome.jsonc"];

/// The first version that formats SCSS and YAML.
const SCSS_AND_YAML: (u32, u32) = (2, 6);

/// The first version whose report holds what its fixes write. Those before put
/// a sentence about the fix there.
const FIXES: (u32, u32) = (2, 5);

/// What a project says about Biome, as seen from one of its files.
struct Setup<'a> {
    /// The folder of the configuration nearest to the file, from where Biome
    /// finds the ones above it.
    folder: &'a Path,
    /// Nearest first. One that cannot be read is `null`.
    configs: Vec<Value>,
    program: Option<PathBuf>,
}

impl<'a> Setup<'a> {
    fn of(project_root: &Path, file: &'a Path, env: &NodeEnv) -> Option<Self> {
        let folders = || file.ancestors().skip(1).take_while(|folder| folder.starts_with(project_root));
        let config = |folder: &Path| CONFIG_FILES.iter().map(|name| folder.join(name)).find(|config| config.is_file());
        let folder = folders().find(|folder| config(folder).is_some())?;
        let read = |config: PathBuf| {
            let text = std::fs::read_to_string(config).unwrap_or_default();
            serde_json::from_str(&strip_json_comments(&text)).unwrap_or_default()
        };
        Some(Self {
            folder,
            configs: folders().filter_map(config).map(read).collect(),
            program: folders().find_map(|folder| project_program(folder, "biome")).or_else(|| on_path(env)),
        })
    }

    /// Whether `tool` ("formatter", "linter") is turned on or off, for all files
    /// or in the `part` about some.
    fn is_enabled(&self, part: Option<&str>, tool: &str) -> Option<bool> {
        self.configs.iter().find_map(|config| part.map_or(config, |part| &config[part])[tool]["enabled"].as_bool())
    }

    fn command(&self, program: &Path, env: &NodeEnv) -> CommandSpec {
        with_node(CommandSpec::new(program, self.folder), env)
    }
}

/// One installed for all projects, on the `PATH` or in Node's global folder.
fn on_path(env: &NodeEnv) -> Option<PathBuf> {
    let names = if cfg!(windows) { ["biome.exe", "biome.cmd"] } else { ["biome"; 2] };
    let folders: Vec<PathBuf> = env.path.as_deref().map(|path| std::env::split_paths(path).collect()).unwrap_or_default();
    let on_path = folders.iter().flat_map(|folder| names.map(|name| folder.join(name))).find(|program| program.is_file());
    on_path.or_else(|| node_global::find("biome", env).filter(|found| found.leading_args.is_empty()).map(|found| found.binary))
}

/// Whether Biome reads its configuration from `file`.
pub(crate) fn is_config(file: &Path) -> bool {
    file.file_name().is_some_and(|name| CONFIG_FILES.iter().any(|config| name == *config))
}

/// What formats `file`: the project's Biome, given the text on its standard
/// input. `None` in a project that is not set up for it, or that has it do
/// something else only.
pub(crate) fn formatter(language_id: &str, project_root: &Path, file: &Path) -> Option<Result<CommandSpec, String>> {
    formatter_in(language_id, project_root, file, &NodeEnv::current())
}

fn formatter_in(language_id: &str, project_root: &Path, file: &Path, env: &NodeEnv) -> Option<Result<CommandSpec, String>> {
    let (_, part) = LANGUAGES.iter().find(|(language, _)| *language == language_id)?;
    let setup = Setup::of(project_root, file, env)?;
    // It leaves markup alone until told otherwise.
    let is_on = setup.is_enabled(Some(part), "formatter").unwrap_or(*part != "html");
    if !is_on || setup.is_enabled(None, "formatter") == Some(false) {
        return None;
    }
    let Some(program) = &setup.program else {
        return Some(Err("the project uses Biome, which is neither in its node_modules nor on the PATH".to_string()));
    };
    if [SCSS, "yaml"].contains(&language_id) && version_of(program).is_none_or(|version| version < SCSS_AND_YAML) {
        return None;
    }
    let command = setup.command(program, env).args(["format", "--colors=off"]);
    Some(Ok(command.arg(format!("--stdin-file-path={}", file.display()))))
}

/// What checks `file`: the project's Biome. `None` in a project that is not set
/// up for it or turns its linter off, or without it.
pub(crate) fn linter(language_id: &str, project_root: &Path, file: &Path) -> Option<Linter> {
    linter_in(language_id, project_root, file, &NodeEnv::current())
}

fn linter_in(language_id: &str, project_root: &Path, file: &Path, env: &NodeEnv) -> Option<Linter> {
    if !LANGUAGES.iter().any(|(language, _)| *language == language_id) {
        return None;
    }
    let setup = Setup::of(project_root, file, env)?;
    if setup.is_enabled(None, "linter") == Some(false) {
        return None;
    }
    let command = setup.command(setup.program.as_deref()?, env);
    let command = command.args(["lint", "--colors=off", "--max-diagnostics=none", "--reporter=rdjson"]).arg(file.display().to_string());
    let fix_all = setup.command(setup.program.as_deref()?, env).args(["lint", "--write", "--colors=off"]);
    let fix_all = fix_all.arg(format!("--stdin-file-path={}", file.display())).fine_exit_code(1);
    // Given a text on its standard input it reports nothing.
    Some(Linter { name: NAME.to_string(), command, reads_saved_file: true, fix_all: Some(fix_all) })
}

/// The major and minor version of the Biome `program` starts: one in
/// `node_modules/.bin`, or a link into the package itself. `None` for one that
/// came without a package.
fn version_of(program: &Path) -> Option<(u32, u32)> {
    let beside = program.parent()?.parent()?.join("@biomejs").join("biome").join("package.json");
    let own = || Some(std::fs::canonicalize(program).ok()?.parent()?.parent()?.join("package.json"));
    let manifest = std::fs::read_to_string(beside).ok().or_else(|| std::fs::read_to_string(own()?).ok())?;
    let package: Value = serde_json::from_str(&manifest).ok()?;
    let mut numbers = package["version"].as_str()?.split('.').map(str::parse);
    Some((numbers.next()?.ok()?, numbers.next()?.ok()?))
}

/// Reads the report `linter` wrote about the file at its command's end, which
/// holds `source`. Where there is none, what it says is wrong.
pub(crate) fn findings(linter: &Linter, source: &str, stdout: &str, stderr: &str) -> Result<Vec<LintFinding>, String> {
    let Ok(report) = serde_json::from_str::<Value>(stdout.trim()) else { return Err(first_problem(stderr)) };
    let file = linter.command.args.last().map(Path::new).and_then(Path::extension);
    let is_markup = file.is_some_and(|extension| ["html", "htm", "svelte"].iter().any(|markup| extension.eq_ignore_ascii_case(markup)));
    let has_fixes = version_of(&linter.command.program).is_some_and(|version| version >= FIXES);
    let fixes = match (has_fixes, is_markup) {
        (false, _) => Fixes::Unknown,
        (true, false) => Fixes::InPlace,
        (true, true) => Fixes::FromTheirScript,
    };
    let positions = Positions::of(source);
    let problems = report["diagnostics"].as_array().into_iter().flatten();
    Ok(problems.filter_map(|problem| finding(problem, &positions, fixes)).collect())
}

/// Where a report's fixes are.
#[derive(Clone, Copy, PartialEq)]
enum Fixes {
    Unknown,
    InPlace,
    /// Each is placed as if the script or style with its problem were all of
    /// the file, but by the file's lines.
    FromTheirScript,
}

/// The text of the script or style that holds `byte`.
fn embedded_around(source: &str, byte: usize) -> Option<Range<usize>> {
    ["script", "style"].iter().find_map(|tag| {
        let start = source[..byte].rfind(&format!("<{tag}"))?;
        let start = start + source[start..].find('>')? + 1;
        let end = start + source[start..].find(&format!("</{tag}"))?;
        (start..end).contains(&byte).then_some(start..end)
    })
}

fn finding(problem: &Value, positions: &Positions, fixes: Fixes) -> Option<LintFinding> {
    let rule = problem["code"]["value"].as_str();
    // What of it is safe is not told, so that none is applied unseen.
    let (start, end) = positions.bytes(&problem["location"]["range"])?;
    let embedded = (fixes == Fixes::FromTheirScript).then(|| embedded_around(positions.source, start)).flatten();
    let fix = |suggestion: &Value| {
        let (mut start, mut end) = positions.bytes(&suggestion["range"])?;
        if fixes == Fixes::FromTheirScript {
            let embedded = embedded.as_ref()?;
            (start, end) = (embedded.start + start, embedded.start + end);
            if end > embedded.end || !positions.source.is_char_boundary(start) || !positions.source.is_char_boundary(end) {
                return None;
            }
        }
        let edits = vec![SaveEdit { start, end, text: suggestion["text"].as_str()?.to_string() }];
        Some(LintFix { title: None, edits, is_automatic: false })
    };
    let suggestions = problem["suggestions"].as_array().filter(|_| fixes != Fixes::Unknown);
    Some(LintFinding {
        range: start..end,
        severity: if problem["severity"] == "ERROR" { ProblemSeverity::Error } else { ProblemSeverity::Warning },
        message: problem["message"].as_str()?.to_string(),
        rule: rule.filter(|rule| *rule != "parse").map(str::to_string),
        is_syntax: rule == Some("parse"),
        fixes: suggestions.into_iter().flatten().filter_map(fix).collect(),
    })
}

/// The first thing Biome says is wrong, which is below a ruled line and marked
/// with a cross.
fn first_problem(stderr: &str) -> String {
    if stderr.contains("`rdjson`") {
        return "this version of it is too old: 2.3 or newer is needed".to_string();
    }
    let problem = stderr.lines().find_map(|line| line.trim().strip_prefix("× "));
    problem.unwrap_or("it gave no report").to_string()
}

/// Where Biome's positions are in a text's bytes: lines and characters, both
/// counted from 1. One past the text is its end.
struct Positions<'a> {
    source: &'a str,
    /// The byte each line starts at.
    lines: Vec<usize>,
}

impl<'a> Positions<'a> {
    fn of(source: &'a str) -> Self {
        let starts = source.match_indices('\n').map(|(at, _)| at + 1);
        Self { source, lines: std::iter::once(0).chain(starts).collect() }
    }

    fn byte_at(&self, position: &Value) -> Option<usize> {
        let number = |name: &str| usize::try_from(position[name].as_u64()?).ok()?.checked_sub(1);
        let (line, column) = (number("line")?, number("column")?);
        let Some(start) = self.lines.get(line) else { return Some(self.source.len()) };
        let end = self.lines.get(line + 1).copied().unwrap_or(self.source.len());
        let line = &self.source[*start..end];
        Some(start + line.char_indices().nth(column).map_or(line.len(), |(at, _)| at))
    }

    fn bytes(&self, range: &Value) -> Option<(usize, usize)> {
        let start = self.byte_at(&range["start"])?;
        Some((start, self.byte_at(&range["end"])?.max(start)))
    }
}

#[cfg(test)]
#[path = "biome_test.rs"]
mod biome_test;
