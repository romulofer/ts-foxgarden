//! The names a bundler's configuration gives folders and files, for imports:
//! `resolve.alias` of `vite.config.ts` and `kit.alias` of `svelte.config.js`.
//!
//! The file is code, which is not run: a value counts by the texts in it, put
//! one after the other (`path.resolve(__dirname, 'src')`,
//! `fileURLToPath(new URL('./src', import.meta.url))`), and only where
//! something is there.

use std::path::{Path, PathBuf};

use fg_extension::{ModulePathFolder, ModulePathName, ModulePathTargets, Walk, walk_tree};
use tree_sitter::Node;

const NAMES: &[&str] = &["vite.config", "vitest.config", "svelte.config"];
const ENDINGS: &[&str] = &["ts", "js", "mts", "mjs", "cts", "cjs"];

/// Adds what `typed`, a path up to its last `/`, may go on with, by the
/// configurations in the nearest folder that has one. What is known already is
/// left out: SvelteKit writes its aliases into a `tsconfig.json` too.
pub(crate) fn add_targets(file: &Path, typed: &str, into: &mut ModulePathTargets) {
    let Some((folder, sources)) = file.ancestors().skip(1).find_map(|folder| {
        let sources = configurations(folder);
        (!sources.is_empty()).then_some((folder, sources))
    }) else {
        return;
    };
    for (key, target) in sources.iter().flat_map(|source| aliases(source)) {
        // Both spellings of a folder: `@/` for `src/`, and SvelteKit's `@/*`.
        let key = key.trim_end_matches('*').trim_end_matches('/');
        let Some(path) = placed(folder, target.trim_end_matches('*')).filter(|_| !key.is_empty()) else { continue };
        let is_folder = path.is_dir();
        let name = if is_folder { format!("{key}/") } else { key.to_string() };
        if let Some(rest) = name.strip_prefix(typed).filter(|rest| !rest.is_empty()) {
            if into.names.iter().all(|known| known.text != rest) {
                into.names.push(ModulePathName { text: rest.to_string(), detail: Some(target.clone()) });
            }
        } else if is_folder && let Some(inside) = typed.strip_prefix(&name) {
            let path = path.join(inside);
            let is_known = |known: &ModulePathFolder| known.path.canonicalize().ok() == path.canonicalize().ok();
            if !into.folders.iter().any(is_known) {
                into.folders.push(ModulePathFolder { path, ending: None });
            }
        }
    }
}

/// The text of each configuration in `folder` that names something.
fn configurations(folder: &Path) -> Vec<String> {
    let paths = NAMES.iter().flat_map(|name| ENDINGS.iter().map(move |ending| folder.join(format!("{name}.{ending}"))));
    paths.filter_map(|path| std::fs::read_to_string(path).ok()).collect()
}

/// Where `target` is, if anything is there: Vite reads one that starts with `/`
/// from the project on.
fn placed(folder: &Path, target: &str) -> Option<PathBuf> {
    [folder.join(target), folder.join(target.trim_start_matches('/'))].into_iter().find(|path| path.exists())
}

/// Each name `source` gives, with the path it stands for.
fn aliases(source: &str) -> Vec<(String, String)> {
    let mut found = Vec::new();
    let mut parser = tree_sitter::Parser::new();
    if !source.contains("alias") || parser.set_language(&tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into()).is_err() {
        return found;
    }
    let Some(tree) = parser.parse(source, None) else { return found };
    walk_tree(tree.root_node(), |node, _| {
        let Some(("alias", value)) = named_value(node, source) else { return Walk::Descend };
        for entry in value.named_children(&mut value.walk()) {
            if let Some((name, path)) = named_value(entry, source) {
                found.extend(path_in(path, source).map(|path| (name.to_string(), path)));
            } else if entry.kind() == "object" {
                // `{ find: '@', replacement: ... }`, one that is a pattern left out.
                let of = |wanted: &str| {
                    entry.named_children(&mut entry.walk()).find_map(|pair| named_value(pair, source).filter(|(name, _)| *name == wanted))
                };
                if let (Some((_, find)), Some((_, replacement))) = (of("find"), of("replacement"))
                    && find.kind() == "string"
                {
                    found.extend(path_in(find, source).zip(path_in(replacement, source)));
                }
            }
        }
        Walk::Skip
    });
    found
}

/// The name and the value of `name: value` in an object.
fn named_value<'a>(node: Node<'a>, source: &'a str) -> Option<(&'a str, Node<'a>)> {
    if node.kind() != "pair" {
        return None;
    }
    let name = source.get(node.child_by_field_name("key")?.byte_range())?;
    Some((name.trim_matches(['\'', '"']), node.child_by_field_name("value")?))
}

/// The path that `value` comes to: the texts in it, one in the other.
fn path_in(value: Node, source: &str) -> Option<String> {
    let mut parts = Vec::new();
    walk_tree(value, |node, _| match node.kind() {
        "string_fragment" => {
            parts.extend(source.get(node.byte_range()));
            Walk::Skip
        }
        // What stands there is known only when it runs.
        "template_substitution" => {
            parts.clear();
            Walk::Stop
        }
        _ => Walk::Descend,
    });
    (!parts.is_empty()).then(|| parts.join("/"))
}

#[cfg(test)]
#[path = "config_aliases_test.rs"]
mod config_aliases_test;
