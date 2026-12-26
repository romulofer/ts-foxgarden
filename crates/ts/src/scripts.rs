//! The scripts a `package.json` declares, as tasks the command palette lists.
//!
//! Each runs through the package manager the project's lockfile names, in the
//! project root, its output streaming into the build panel.

use std::path::Path;

use fg_extension::{CommandSpec, ProjectTask, RunTask};

use crate::workspaces;

/// The package managers a project can pin.
const MANAGERS: [&str; 4] = ["npm", "pnpm", "yarn", "bun"];

/// Lockfiles, and the package manager each one means, in the order they are
/// looked for. A project with none is taken to use npm.
const LOCKFILES: [(&str, &str); 4] = [("pnpm-lock.yaml", "pnpm"), ("yarn.lock", "yarn"), ("bun.lock", "bun"), ("bun.lockb", "bun")];

/// The package manager of the project at `project_root`: the one its lockfile
/// names, else the one `package.json`'s `packageManager` field pins
/// (`"yarn@4.1.0"`), else npm.
pub(crate) fn package_manager(project_root: &Path) -> &'static str {
    LOCKFILES
        .iter()
        .find(|(lockfile, _)| project_root.join(lockfile).is_file())
        .map(|(_, manager)| *manager)
        .or_else(|| pinned_manager(project_root))
        .unwrap_or("npm")
}

fn pinned_manager(project_root: &Path) -> Option<&'static str> {
    let package = package_json(project_root)?;
    let pinned = package.get("packageManager")?.as_str()?;
    MANAGERS.into_iter().find(|manager| pinned.split('@').next() == Some(manager))
}

/// One task per script in `project_root/package.json`, by name, then one per
/// script of each workspace member (`workspaces::members`), named by the
/// member's package. Nothing for a `package.json` that is missing or is not a
/// JSON object with a `scripts` object.
pub(crate) fn tasks(project_root: &Path) -> Vec<ProjectTask> {
    let manager = package_manager(project_root);
    let mut tasks = package_tasks(project_root, manager, None);
    for member in workspaces::members(project_root) {
        let name = package_name(&member).unwrap_or_else(|| workspaces::relative(project_root, &member));
        tasks.extend(package_tasks(&member, manager, Some(&name)));
    }
    tasks
}

/// The scripts of the package in `dir`, run there: a member's script runs in
/// its own directory, which every one of the managers resolves against the
/// workspace it sits in.
fn package_tasks(dir: &Path, manager: &str, member: Option<&str>) -> Vec<ProjectTask> {
    let Some(package) = package_json(dir) else { return Vec::new() };
    let Some(scripts) = package.get("scripts").and_then(|scripts| scripts.as_object()) else { return Vec::new() };
    let mut names: Vec<&str> = scripts.iter().filter(|(_, command)| command.is_string()).map(|(name, _)| name.as_str()).collect();
    names.sort_unstable();
    names
        .into_iter()
        .map(|name| ProjectTask {
            label: match member {
                None => format!("{manager}: {name}"),
                Some(member) => format!("{manager}: {member} \u{203a} {name}"),
            },
            command: CommandSpec::new(program(manager), dir.to_path_buf()).args(["run", name]),
            report_dirs: Vec::new(),
        })
        .collect()
}

/// The scripts that run a package, by convention, the one for development
/// first: `start` may take a build beforehand.
const RUN_SCRIPTS: [&str; 3] = ["dev", "start", "serve"];

/// The script that runs the project: the root package's own, else one for each
/// workspace member that has one, run in its directory.
pub(crate) fn run_tasks(project_root: &Path) -> Vec<RunTask> {
    if let Some(script) = run_script(project_root) {
        return vec![RunTask { label: script.to_string(), task: format!("run {script}"), dir: None }];
    }
    workspaces::members(project_root)
        .into_iter()
        .filter_map(|member| {
            let script = run_script(&member)?;
            let dir = workspaces::relative(project_root, &member);
            let name = package_name(&member).unwrap_or_else(|| dir.clone());
            Some(RunTask { label: format!("{name} \u{203a} {script}"), task: format!("run {script}"), dir: Some(dir.into()) })
        })
        .collect()
}

fn run_script(dir: &Path) -> Option<&'static str> {
    let package = package_json(dir)?;
    let scripts = package.get("scripts")?;
    RUN_SCRIPTS.into_iter().find(|script| scripts.get(script).is_some_and(|command| command.is_string()))
}

/// The project's package manager with `arguments`, as written after its name:
/// `run build`, `install`.
pub(crate) fn command(project_root: &Path, arguments: &[String]) -> CommandSpec {
    CommandSpec::new(program(package_manager(project_root)), project_root).args(arguments)
}

/// The project's `test` script, unless it is the one `npm init` writes, which
/// only fails.
pub(crate) fn test_script(project_root: &Path) -> Option<String> {
    let script = package_json(project_root)?.get("scripts")?.get("test")?.as_str()?.trim().to_string();
    (!script.is_empty() && !script.contains("no test specified")).then_some(script)
}

/// Whether the project's own `package.json` declares a dependency on `package`.
pub(crate) fn declares(project_root: &Path, package: &str) -> bool {
    let json = package_json(project_root).unwrap_or_default();
    ["dependencies", "devDependencies"].iter().any(|section| json[section].get(package).is_some())
}

fn package_json(dir: &Path) -> Option<serde_json::Value> {
    serde_json::from_str(&std::fs::read_to_string(dir.join("package.json")).ok()?).ok()
}

fn package_name(dir: &Path) -> Option<String> {
    Some(package_json(dir)?.get("name")?.as_str()?.to_string())
}

/// The package managers but bun are scripts (`npm.cmd`) on Windows, which a
/// process is not started from by the bare name; bun is a program (`bun.exe`).
pub(crate) fn program(manager: &str) -> String {
    match (cfg!(windows), manager) {
        (false, _) => manager.to_string(),
        (true, "bun") => "bun.exe".to_string(),
        (true, _) => format!("{manager}.cmd"),
    }
}

#[cfg(test)]
#[path = "scripts_test.rs"]
mod scripts_test;
