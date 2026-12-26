//! Running a script: the `node` a project asks for, and the process that
//! launches the file with it.
//!
//! There is nothing to compile, so a run starts the file at once. TypeScript
//! files run too, on Node's own type stripping (on by default from 22.18), or on
//! Bun's, which a project that uses Bun runs its files with.

use std::path::{Path, PathBuf};

use fg_extension::{
    CommandSpec, LocalizedText, PROJECT_CONFIG_FILE, PROJECT_SETTINGS_KEY, ProjectSettingContribution, ProjectSettingKind, RunSpec, interpreter_of_file,
};

use crate::report::{remove_reports, report_path};
use crate::NODE_TOOL;
use crate::rerun;
use crate::scripts;
use crate::test_entry::SEPARATOR;

/// The process that runs `run.entry_point`, a path to the file, with `node`
/// from the path (`bun` for a project whose package manager is Bun). Output is not buffered by Node when it is a pipe, so the
/// run panel sees it as it happens. Unless the run names a working directory,
/// it runs in the file's package ([`package_dir`]), so a workspace member's
/// script finds its own `.env`, config and relative paths.
pub(crate) fn command(project_root: &Path, run: &RunSpec) -> CommandSpec {
    let cwd = run.working_dir.clone().unwrap_or_else(|| package_dir(project_root, Path::new(&run.entry_point)));
    let mut spec = CommandSpec::new(runtime(project_root), cwd)
        .args(run.vm_arguments())
        .arg(run.entry_point.clone())
        .args(run.program_arguments());
    for (key, value) in &run.env {
        spec = spec.env(key.clone(), value.clone());
    }
    spec
}

/// Whether `entry_point` is a file that `node` runs as it is, or a test in one,
/// in a folder of any kind. JSX is only Bun's to run, and a `.d.ts` holds
/// nothing to.
pub(crate) fn is_script(project_root: &Path, entry_point: &str) -> bool {
    let file = entry_point.split(SEPARATOR).next().unwrap_or_default();
    let extension = Path::new(file).extension().and_then(|extension| extension.to_str()).unwrap_or_default();
    if extension.is_empty() {
        return interpreter_of_file(Path::new(file)).is_some_and(|name| name == "node" || name == "nodejs");
    }
    let is_declaration = [".d.ts", ".d.mts", ".d.cts"].iter().any(|ending| file.ends_with(ending));
    match extension {
        "js" | "mjs" | "cjs" | "ts" | "mts" | "cts" => !is_declaration,
        "jsx" | "tsx" => scripts::package_manager(project_root) == "bun",
        _ => false,
    }
}

/// What runs a project's tests.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Runner {
    Vitest,
    Jest,
    Bun,
    /// Playwright's (`@playwright/test`), for the files that import it.
    Playwright,
    /// Node's own (`node --test`), when the project names no other.
    Node,
}

/// The directory of the package `file` belongs to: the nearest one above it,
/// up to `project_root`, with a `package.json` of its own, else `project_root`.
/// A workspace member's tests run from there, which is where its runner looks
/// for its configuration.
pub(crate) fn package_dir(project_root: &Path, file: &Path) -> PathBuf {
    let file = project_root.join(file);
    file.ancestors()
        .skip(1)
        .take_while(|dir| dir.starts_with(project_root))
        .find(|dir| dir.join("package.json").is_file())
        .unwrap_or(project_root)
        .to_path_buf()
}

/// The test runner of `file`, in the package at `package_dir` of the project
/// at `project_root`: Playwright's when the package or the root declares it and
/// the file imports it (a project often has both browser tests and unit tests),
/// else the one the package declares in its dependencies, else the one the root
/// does (a workspace often declares its tools once, at the root), else Bun's
/// when it is a Bun project, else Node's own.
pub(crate) fn runner(project_root: &Path, package_dir: &Path, file: &Path) -> Runner {
    let read = |dir: &Path| -> serde_json::Value {
        let text = std::fs::read_to_string(dir.join("package.json")).unwrap_or_default();
        serde_json::from_str(&text).unwrap_or_default()
    };
    let packages = if package_dir == project_root { vec![read(project_root)] } else { vec![read(package_dir), read(project_root)] };
    let declares = |package: &serde_json::Value, name: &str| ["dependencies", "devDependencies"].iter().any(|section| package.get(section).and_then(|deps| deps.get(name)).is_some());
    let imports_playwright = || std::fs::read_to_string(file).is_ok_and(|source| source.contains(PLAYWRIGHT));
    if packages.iter().any(|package| declares(package, PLAYWRIGHT)) && imports_playwright() {
        return Runner::Playwright;
    }
    let declared = packages.iter().find_map(|package| {
        if declares(package, "vitest") {
            Some(Runner::Vitest)
        } else if declares(package, "jest") {
            Some(Runner::Jest)
        } else {
            None
        }
    });
    match declared {
        Some(runner) => runner,
        None if scripts::package_manager(project_root) == "bun" => Runner::Bun,
        None => Runner::Node,
    }
}

/// Playwright's projects, a browser each most often.
const PLAYWRIGHT_SETTING: &str = "ts.playwright-projects";

pub(crate) fn playwright_setting() -> ProjectSettingContribution {
    let text = |en: &str, pt: &str| vec![LocalizedText::new("en-US", en), LocalizedText::new("pt-BR", pt)];
    ProjectSettingContribution {
        id: PLAYWRIGHT_SETTING.to_string(),
        build_tool_ids: vec![NODE_TOOL.to_string()],
        label: text("Playwright projects", "Projetos do Playwright"),
        hint: text(
            "The projects of playwright.config that tests run in, separated by commas: chromium, firefox. Empty for all of them.",
            "Os projetos do playwright.config em que os testes rodam, separados por vírgulas: chromium, firefox. Vazio para todos.",
        ),
        kind: ProjectSettingKind::Text,
    }
}

/// `--project=<name>` for each one chosen in the project's settings.
fn playwright_projects(project_root: &Path) -> Vec<String> {
    let chosen = || {
        let text = std::fs::read_to_string(project_root.join(PROJECT_CONFIG_FILE)).ok()?;
        let config: serde_json::Value = serde_json::from_str(&text).ok()?;
        Some(config[PROJECT_SETTINGS_KEY][PLAYWRIGHT_SETTING].as_str()?.to_string())
    };
    let chosen = chosen().unwrap_or_default();
    chosen.split(',').map(str::trim).filter(|name| !name.is_empty()).map(|name| format!("--project={name}")).collect()
}

/// The package Playwright's test runner comes in.
const PLAYWRIGHT: &str = "@playwright/test";

/// The process that runs the tests `filter` names: `<file>` alone for the
/// whole file, or `<file>::<group>::<test>` for a group or one test, the entry
/// point of a test marker; or what [`rerun::failed_filter`] gives, a file and a
/// regular expression for the names of its tests. It also writes the run's report (see `report`),
/// which a report left by an earlier run, by this runner or another, does not
/// outlive. It runs in the file's package ([`package_dir`]), so a workspace
/// member's tests run with that member's runner and configuration.
pub(crate) fn test_command(project_root: &Path, filter: &str) -> CommandSpec {
    let file = rerun::file_of(filter);
    let package = package_dir(project_root, Path::new(file));
    let runner = runner(project_root, &package, Path::new(file));
    remove_reports(project_root);
    with_report(project_root, &package, filter, runner, &report_path(project_root, runner))
}

/// The process that runs all of the project's tests, and the runner if it is
/// known: the one the `test` script calls, with the script's own arguments, or
/// the one the project declares where it has no such script. That one also writes
/// the run's report. A script that does anything else is run as it is, by the
/// package manager, and tells no results.
pub(crate) fn all_tests_command(project_root: &Path) -> (CommandSpec, Option<Runner>) {
    remove_reports(project_root);
    let (runner, arguments) = match scripts::test_script(project_root) {
        None => (declared_runner(project_root), Vec::new()),
        Some(script) => match runner_of_script(&script) {
            Some(known) => known,
            None => return (scripts::command(project_root, &["run".to_string(), "test".to_string()]), None),
        },
    };
    let report = report_path(project_root, runner);
    (reporting(project_root, project_root, runner, arguments, None, &report.display().to_string()), Some(runner))
}

/// What runs all the tests of a project without a `test` script.
fn declared_runner(project_root: &Path) -> Runner {
    match runner(project_root, project_root, Path::new("")) {
        Runner::Node | Runner::Bun if scripts::declares(project_root, PLAYWRIGHT) => Runner::Playwright,
        runner => runner,
    }
}

/// The runner `script` calls and what it is given, unless a shell is needed to
/// read the script.
fn runner_of_script(script: &str) -> Option<(Runner, Vec<String>)> {
    if script.contains(['&', '|', ';', '<', '>', '$', '`', '(', ')', '\n']) {
        return None;
    }
    let mut words = fg_extension::split_arguments(script);
    let first = |words: &[String], at: usize| words.get(at).cloned().unwrap_or_default();
    let (runner, taken) = match first(&words, 0).as_str() {
        "vitest" => (Runner::Vitest, if ["run", "watch", "dev"].contains(&first(&words, 1).as_str()) { 2 } else { 1 }),
        "jest" => (Runner::Jest, 1),
        "bun" if first(&words, 1) == "test" => (Runner::Bun, 2),
        "playwright" if first(&words, 1) == "test" => (Runner::Playwright, 2),
        "node" if words.iter().any(|word| word == "--test") => (Runner::Node, 1),
        _ => return None,
    };
    // Node reads such a name itself; for the others the shell does.
    if runner != Runner::Node && script.contains(['*', '?', '[', '~']) {
        return None;
    }
    words.drain(..taken);
    // A run ends.
    words.retain(|word| !matches!(word.as_str(), "--watch" | "-w" | "--watchAll"));
    Some((runner, words))
}

/// `command`, a test run, with `options` for the runtime of the tests: before all
/// else where it is `node` or `bun` itself, else in `NODE_OPTIONS`, which every
/// `node` a runner starts takes (Node says which options it refuses there).
pub(crate) fn with_runtime_options(mut command: CommandSpec, options: &[String]) -> CommandSpec {
    let program = command.program.file_stem().unwrap_or_default();
    if program == "node" || program == "bun" {
        command.args.splice(0..0, options.iter().cloned());
        return command;
    }
    with_node_options(command, options)
}

/// `command` with `options` for every `node` that it starts, in `NODE_OPTIONS`.
pub(crate) fn with_node_options(command: CommandSpec, options: &[String]) -> CommandSpec {
    const VARIABLE: &str = "NODE_OPTIONS";
    let set = command.env.iter().rev().find(|(name, _)| name == VARIABLE).map(|(_, value)| value.clone());
    let set = set.or_else(|| std::env::var(VARIABLE).ok()).filter(|set| !set.trim().is_empty());
    let options = options.iter().map(|option| quoted_option(option));
    let value: Vec<String> = set.into_iter().chain(options).collect();
    command.env(VARIABLE, value.join(" "))
}

/// `option` as `NODE_OPTIONS` takes it: in double quotes where it has a space.
fn quoted_option(option: &str) -> String {
    if !option.contains([' ', '"']) {
        return option.to_string();
    }
    format!("\"{}\"", option.replace('\\', "\\\\").replace('"', "\\\""))
}

/// [`test_command`] for a run that is debugged: a test may take as long as it is
/// paused.
pub(crate) fn unhurried_test_command(project_root: &Path, filter: &str) -> CommandSpec {
    let file = Path::new(rerun::file_of(filter));
    let runner = runner(project_root, &package_dir(project_root, file), file);
    test_command(project_root, filter).args(no_time_limit(runner))
}

/// [`all_tests_command`] for a run that is debugged.
pub(crate) fn unhurried_all_tests_command(project_root: &Path) -> CommandSpec {
    let (command, runner) = all_tests_command(project_root);
    command.args(runner.and_then(no_time_limit))
}

/// The argument that lets a test of `runner` take as long as it needs.
fn no_time_limit(runner: Runner) -> Option<String> {
    let limit = match runner {
        Runner::Vitest => Some("--testTimeout=0"),
        // Zero is no time at all to it.
        Runner::Jest => Some("--testTimeout=2147483647"),
        Runner::Playwright => Some("--timeout=0"),
        // `node --test` has no limit of its own.
        Runner::Node | Runner::Bun => None,
    };
    limit.map(str::to_string)
}

fn with_report(project_root: &Path, package: &Path, filter: &str, runner: Runner, report: &Path) -> CommandSpec {
    let report = report.display().to_string();
    let file = rerun::file_of(filter).to_string();
    let names: Vec<&str> = filter.split(SEPARATOR).skip(1).collect();
    // What the names of the tests to run have to match, each runner's own way.
    let pattern = match (rerun::pattern_of(filter), names.last()) {
        (Some(pattern), _) => Some(pattern.to_string()),
        (None, None) => None,
        (None, Some(name)) => Some(match runner {
            // These match it against the names of the groups and the test, joined by spaces.
            Runner::Vitest | Runner::Jest | Runner::Bun => name_pattern(&names.join(" ")),
            // Matched against the project, file, groups and test names, joined by spaces.
            Runner::Playwright => escape_regex(&names.join(" ")),
            // `node --test` matches a name against the test's own, and runs a group's tests when the group matches.
            Runner::Node => escape_regex(name),
        }),
    };
    let what = match runner {
        // A file argument is a regular expression over the test files' paths.
        Runner::Playwright => escape_regex(&Path::new(&file).strip_prefix(package).map(|path| path.display().to_string()).unwrap_or(file)),
        _ => file,
    };
    reporting(project_root, package, runner, vec![what], pattern, &report)
}

/// `runner` started in `package` with `arguments`, for the tests whose names match
/// `pattern`, writing its report to `report`.
fn reporting(project_root: &Path, package: &Path, runner: Runner, arguments: Vec<String>, pattern: Option<String>, report: &str) -> CommandSpec {
    let cwd = package.to_path_buf();
    match runner {
        Runner::Vitest | Runner::Jest => {
            let name = if runner == Runner::Vitest { "vitest" } else { "jest" };
            let mut spec = local_binary(project_root, package, name);
            if runner == Runner::Vitest {
                spec = spec.arg("run");
            }
            spec = spec.args(arguments);
            if let Some(pattern) = pattern {
                spec = spec.args(["-t".to_string(), pattern]);
            }
            // The console keeps its own reporter; the report is written beside it.
            if runner == Runner::Vitest {
                spec.args(["--reporter=default".to_string(), "--reporter=junit".to_string(), format!("--outputFile.junit={report}")])
            } else {
                spec.args(["--json".to_string(), format!("--outputFile={report}")])
            }
        }
        Runner::Bun => {
            let mut spec = CommandSpec::new(scripts::program("bun"), cwd).args(["test"]).args(arguments);
            if let Some(pattern) = pattern {
                spec = spec.args(["-t".to_string(), pattern]);
            }
            spec.args(["--reporter=junit".to_string(), format!("--reporter-outfile={report}")])
        }
        Runner::Playwright => {
            let mut spec = local_binary(project_root, package, "playwright").arg("test").args(arguments);
            if let Some(pattern) = pattern {
                spec = spec.args(["-g".to_string(), pattern]);
            }
            spec = spec.args(playwright_projects(project_root));
            spec.arg("--reporter=list,junit").env("PLAYWRIGHT_JUNIT_OUTPUT_FILE", report)
        }
        Runner::Node => {
            let mut spec = CommandSpec::new(if cfg!(windows) { "node.exe" } else { "node" }, cwd).arg("--test");
            if let Some(pattern) = pattern {
                spec = spec.arg(format!("--test-name-pattern={pattern}"));
            }
            spec.args([
                "--test-reporter=spec".to_string(),
                "--test-reporter-destination=stdout".to_string(),
                "--test-reporter=junit".to_string(),
                format!("--test-reporter-destination={report}"),
            ])
            .args(arguments)
        }
    }
}

/// `<name>` from the package's own `node_modules/.bin`, else from the
/// project root's (where a workspace hoists its tools), else `npx` without
/// installing anything; run in the package's directory either way.
fn local_binary(project_root: &Path, package: &Path, name: &str) -> CommandSpec {
    let file_name = if cfg!(windows) { format!("{name}.cmd") } else { name.to_string() };
    let installed = [package, project_root].into_iter().map(|dir| dir.join("node_modules").join(".bin").join(&file_name)).find(|bin| bin.is_file());
    match installed {
        Some(bin) => CommandSpec::new(bin, package.to_path_buf()),
        None => CommandSpec::new(scripts::program("npx"), package.to_path_buf()).args(["--no-install", name]),
    }
}

/// `name`, the name of a test or a table of tests, as a regular expression:
/// literal, except that the placeholders a table's name is filled in from
/// (`%s`, `%i`, `%#`, `$name`, `$row.field`) match anything. A plain name
/// that happens to hold one matches a little more than itself, which runs a
/// test too many rather than none.
fn name_pattern(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut rest = name;
    while let Some(ch) = rest.chars().next() {
        let placeholder = match ch {
            '%' => rest[1..].chars().next().filter(|c| "sdifjopc#$".contains(*c)).map(|_| 2),
            '$' => {
                let name_len = rest[1..].find(|c: char| !(c.is_alphanumeric() || c == '_' || c == '.')).unwrap_or(rest.len() - 1);
                let name = rest[1..1 + name_len].trim_end_matches('.');
                name.chars().next().filter(|c| c.is_alphabetic() || *c == '_').map(|_| 1 + name.len())
            }
            _ => None,
        };
        match placeholder {
            Some(len) => {
                out.push_str(".*");
                rest = &rest[len..];
            }
            None => {
                // `%%` is a literal `%` in a table's name, and itself in a plain one.
                if let Some(after) = rest.strip_prefix("%%") {
                    out.push_str("%%?");
                    rest = after;
                } else {
                    out.push_str(&escape_regex(&ch.to_string()));
                    rest = &rest[ch.len_utf8()..];
                }
            }
        }
    }
    out
}

/// `text` as a regular expression that matches exactly itself.
pub(crate) fn escape_regex(text: &str) -> String {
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
