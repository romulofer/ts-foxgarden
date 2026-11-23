//! The scripts a `package.json` declares, as tasks the command palette lists.
//!
//! Each runs through the package manager the project's lockfile names, in the
//! project root, its output streaming into the build panel.

use std::path::Path;

use fg_extension::{CommandSpec, ProjectTask};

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
    let text = std::fs::read_to_string(project_root.join("package.json")).ok()?;
    let package: serde_json::Value = serde_json::from_str(&text).ok()?;
    let pinned = package.get("packageManager")?.as_str()?;
    MANAGERS.into_iter().find(|manager| pinned.split('@').next() == Some(manager))
}

/// One task per script in `project_root/package.json`, by name. Nothing when
/// the file is missing or is not a JSON object with a `scripts` object.
pub(crate) fn tasks(project_root: &Path) -> Vec<ProjectTask> {
    let Ok(text) = std::fs::read_to_string(project_root.join("package.json")) else { return Vec::new() };
    let Ok(package) = serde_json::from_str::<serde_json::Value>(&text) else { return Vec::new() };
    let Some(scripts) = package.get("scripts").and_then(|scripts| scripts.as_object()) else { return Vec::new() };
    let manager = package_manager(project_root);
    let mut names: Vec<&str> = scripts.iter().filter(|(_, command)| command.is_string()).map(|(name, _)| name.as_str()).collect();
    names.sort_unstable();
    names
        .into_iter()
        .map(|name| ProjectTask {
            label: format!("{manager}: {name}"),
            command: CommandSpec::new(program(manager), project_root.to_path_buf()).args(["run", name]),
            report_dirs: Vec::new(),
        })
        .collect()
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
