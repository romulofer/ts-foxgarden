//! Prettier, for the projects that use it: the one installed there formats the
//! project's files, by the project's own configuration.

use std::path::Path;

use fg_extension::CommandSpec;

use crate::node_global::{self, NodeEnv};
use crate::server::project_program;
use crate::{CSS, HTML, JAVASCRIPT, SCSS, TSX, TYPESCRIPT};

/// The languages Prettier formats, those of other extensions among them.
const LANGUAGES: [&str; 9] = [JAVASCRIPT, TYPESCRIPT, TSX, HTML, CSS, SCSS, "json", "jsonc", "yaml"];

/// Languages it formats with a plugin, which a project has to install and name
/// in its configuration.
const WITH_PLUGIN: [(&str, &str); 1] = [("svelte", "prettier-plugin-svelte")];

/// What formats `file`: the project's Prettier, given the text on its standard
/// input. `None` in a project that does not use it.
pub(crate) fn formatter(language_id: &str, project_root: &Path, file: &Path) -> Option<Result<CommandSpec, String>> {
    formatter_in(language_id, project_root, file, &NodeEnv::current())
}

fn formatter_in(language_id: &str, project_root: &Path, file: &Path, env: &NodeEnv) -> Option<Result<CommandSpec, String>> {
    let plugin = WITH_PLUGIN.iter().find(|(language, _)| *language == language_id).map(|(_, plugin)| *plugin);
    if plugin.is_none() && !LANGUAGES.contains(&language_id) {
        return None;
    }
    let folders: Vec<&Path> = file.ancestors().skip(1).take_while(|folder| folder.starts_with(project_root)).collect();
    if !folders.iter().any(|folder| asks_for_prettier(folder)) {
        return None;
    }
    if plugin.is_some_and(|plugin| !folders.iter().any(|folder| folder.join("node_modules").join(plugin).is_dir())) {
        return None;
    }
    let Some((folder, program)) = folders.iter().find_map(|folder| Some((folder, project_program(folder, "prettier")?))) else {
        return Some(Err("the project uses Prettier, which is not installed in its node_modules".to_string()));
    };
    // `.prettierignore` is read from the folder Prettier runs in.
    let command = CommandSpec::new(program, *folder).arg("--stdin-filepath").arg(file.display().to_string());
    Some(Ok(with_node(command, env)))
}

/// `command` with a `node` to run on, where the `PATH` has none.
fn with_node(command: CommandSpec, env: &NodeEnv) -> CommandSpec {
    let Some(node) = node_global::find("node", env) else { return command };
    let own = node.binary.parent().map(Path::to_path_buf);
    let inherited = env.path.iter().flat_map(std::env::split_paths);
    match std::env::join_paths(own.into_iter().chain(inherited)) {
        Ok(path) => command.env("PATH", path.to_string_lossy()),
        Err(_) => command,
    }
}

/// Whether `folder` holds a configuration of Prettier's, or a package that
/// depends on it. Merely finding it in `node_modules` would not do: other
/// packages bring it along.
fn asks_for_prettier(folder: &Path) -> bool {
    let is_config = |name: &str| name.starts_with(".prettierrc") || name.starts_with("prettier.config.");
    let has_config = std::fs::read_dir(folder)
        .is_ok_and(|entries| entries.flatten().any(|entry| is_config(&entry.file_name().to_string_lossy())));
    has_config || is_named_in(&folder.join("package.json"))
}

fn is_named_in(manifest: &Path) -> bool {
    let Some(package) = std::fs::read_to_string(manifest).ok().and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok()) else {
        return false;
    };
    [&package, &package["dependencies"], &package["devDependencies"]].iter().any(|names| names.get("prettier").is_some())
}

#[cfg(test)]
#[path = "prettier_test.rs"]
mod prettier_test;
