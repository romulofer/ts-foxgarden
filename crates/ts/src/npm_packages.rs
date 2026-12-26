//! Adding the package of an import that leads nowhere to the `package.json` of
//! the file: found at npm's registry by its name, which is sent there only when
//! the user asks for it. What is installed afterwards is up to the user.

use std::path::{Path, PathBuf};

use fg_extension::{FetchText, LibrarySearch, LocalizedText, ProjectFix, walk_tree, Walk};
use serde_json::Value;

use crate::packages::{DECLARED_IN, manifest};
use crate::test_entry::is_test_file;
use crate::{JAVASCRIPT, TSX, TYPESCRIPT, node_builtins};

const REGISTRY: &str = "https://registry.npmjs.org";
const SCRIPTS: &[&str] = &["js", "jsx", "mjs", "cjs", "ts", "tsx", "mts", "cts", "svelte", "vue"];
/// What a fix's id begins with, before `kind`, name and version of each package,
/// a tab between them.
const ID: &str = "npm";

/// The search for the package of the import at `byte` that no `package.json`
/// around the file declares.
pub(crate) fn search(language_id: &str, file: &Path, source: &str, byte: usize) -> Option<LibrarySearch> {
    if ![JAVASCRIPT, TYPESCRIPT, TSX].contains(&language_id) {
        return None;
    }
    let name = package_of(string_at(source, byte)?)?;
    if node_builtins::is_builtin(name) {
        return None;
    }
    manifest_of(file)?;
    let is_declared = |folder: &Path| {
        manifest(folder).is_some_and(|manifest| DECLARED_IN.iter().any(|kind| manifest.get(kind).is_some_and(|names| names.get(name).is_some())))
    };
    if file.ancestors().skip(1).any(is_declared) {
        return None;
    }
    Some(LibrarySearch {
        title: vec![
            LocalizedText::new("en-US", &format!("Search npm for {name}")),
            LocalizedText::new("pt-BR", &format!("Buscar {name} no npm")),
        ],
        name: name.to_string(),
        file: file.to_path_buf(),
    })
}

/// What adds the package that `search` names, with its types where it brings
/// none and the file is TypeScript.
pub(crate) fn found(search: &LibrarySearch, fetch: &FetchText) -> Result<Vec<ProjectFix>, String> {
    let extension = search.file.extension().and_then(|extension| extension.to_str()).unwrap_or_default();
    let Some(manifest) = manifest_of(&search.file).filter(|_| SCRIPTS.contains(&extension)) else { return Ok(Vec::new()) };
    let newest = |name: &str| -> Result<Option<(String, bool)>, String> {
        let told: Value = serde_json::from_str(&fetch(&format!("{REGISTRY}/{}/latest", name.replace('/', "%2F")))?).map_err(|error| error.to_string())?;
        let has_types = ["types", "typings"].iter().any(|key| told.get(key).is_some()) || told.get("exports").is_some_and(|exports| exports.to_string().contains(".d."));
        Ok(told.get("version").and_then(Value::as_str).filter(|version| is_version(version)).map(|version| (version.to_string(), has_types)))
    };
    let Some((version, has_types)) = newest(&search.name)? else { return Ok(Vec::new()) };
    let kind = if is_test_file(&search.file) { "devDependencies" } else { "dependencies" };
    let mut added = vec![(kind, search.name.clone(), version)];
    if !has_types && extension.contains("ts") {
        let types = format!("@types/{}", search.name.trim_start_matches('@').replace('/', "__"));
        if let Ok(Some((version, _))) = newest(&types) {
            added.push(("devDependencies", types, version));
        }
    }
    let names: Vec<String> = added.iter().map(|(_, name, version)| format!("{name} ^{version}")).collect();
    let id = added.iter().fold(ID.to_string(), |id, (kind, name, version)| format!("{id}\t{kind}\t{name}\t{version}"));
    Ok(vec![ProjectFix {
        id,
        title: vec![
            LocalizedText::new("en-US", &format!("Add {} to package.json", names.join(" and "))),
            LocalizedText::new("pt-BR", &format!("Adicionar {} ao package.json", names.join(" e "))),
        ],
        file: Some(manifest),
        also: Vec::new(),
        import: None,
    }])
}

/// `text`, a `package.json`, with what `fix` adds. `None` for another's fix and
/// where all of it is there.
pub(crate) fn apply(fix: &ProjectFix, text: &str) -> Option<String> {
    let mut parts = fix.id.split('\t');
    if parts.next() != Some(ID) {
        return None;
    }
    let mut changed = None;
    while let (Some(kind), Some(name), Some(version)) = (parts.next(), parts.next(), parts.next()) {
        changed = with_package(changed.as_deref().unwrap_or(text), kind, name, version).or(changed);
    }
    changed
}

/// `text` with the package `name` under `kind`, among the others by its name, as
/// npm sorts them. The rest stays as it is laid out.
fn with_package(text: &str, kind: &str, name: &str, version: &str) -> Option<String> {
    // JSON is a value of JavaScript's too.
    let source = format!("({text})");
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&tree_sitter_javascript::LANGUAGE.into()).ok()?;
    let tree = parser.parse(&source, None).filter(|tree| !tree.root_node().has_error())?;
    let pairs = |object: tree_sitter::Node| -> Vec<(String, std::ops::Range<usize>, Option<std::ops::Range<usize>>)> {
        let pairs = object.named_children(&mut object.walk()).filter(|child| child.kind() == "pair").collect::<Vec<_>>();
        let told = pairs.into_iter().filter_map(|pair| {
            let key = serde_json::from_str(&source[pair.child_by_field_name("key")?.byte_range()]).ok()?;
            let value = pair.child_by_field_name("value")?;
            Some((key, pair.byte_range(), (value.kind() == "object").then(|| value.byte_range())))
        });
        told.collect()
    };
    let mut root = None;
    walk_tree(tree.root_node(), |node, _| {
        if node.kind() == "object" {
            root = Some(node);
            return Walk::Stop;
        }
        Walk::Descend
    });
    let root = root?;
    let line_break = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let all = pairs(root);
    let first_indent = all.first().map(|(_, range, _)| indent_before(&source, range.start)).unwrap_or("  ").to_string();
    let entry = format!("{}: \"^{version}\"", Value::from(name));
    let mut changed = source.clone();
    match all.iter().find(|(key, ..)| key == kind) {
        Some((_, _, None)) => return None,
        Some((_, _, Some(object))) => {
            let object = root.descendant_for_byte_range(object.start, object.end)?;
            let entries = pairs(object);
            if entries.iter().any(|(key, ..)| key == name) {
                return None;
            }
            if let Some((_, after, _)) = entries.iter().find(|(key, ..)| key.as_str() > name) {
                let indent = indent_before(&source, after.start);
                let gap = if source[..after.start].ends_with(&format!("\n{indent}")) { format!(",{line_break}{indent}") } else { ", ".to_string() };
                changed.insert_str(after.start, &format!("{entry}{gap}"));
            } else if let Some((_, last, _)) = entries.last() {
                let indent = indent_before(&source, last.start);
                let gap = if source[..last.start].ends_with(&format!("\n{indent}")) { format!(",{line_break}{indent}") } else { ", ".to_string() };
                changed.insert_str(last.end, &format!("{gap}{entry}"));
            } else {
                let inside = format!("{{{line_break}{first_indent}{first_indent}{entry}{line_break}{first_indent}}}");
                changed.replace_range(object.byte_range(), &inside);
            }
        }
        None => {
            let object = format!("\"{kind}\": {{{line_break}{first_indent}{first_indent}{entry}{line_break}{first_indent}}}");
            match all.last() {
                Some((_, last, _)) => changed.insert_str(last.end, &format!(",{line_break}{first_indent}{object}")),
                None => changed.replace_range(root.byte_range(), &format!("{{{line_break}{first_indent}{object}{line_break}}}")),
            }
        }
    }
    Some(changed[1..changed.len() - 1].to_string())
}

/// The white space the line of `at` begins with.
fn indent_before(source: &str, at: usize) -> &str {
    let line = &source[source[..at].rfind('\n').map_or(0, |start| start + 1)..at];
    &line[..line.len() - line.trim_start().len()]
}

/// The nearest `package.json` around `file`.
fn manifest_of(file: &Path) -> Option<PathBuf> {
    file.ancestors().skip(1).map(|folder| folder.join("package.json")).find(|path| path.is_file())
}

/// What the string that `byte` is in, or at the start of, holds.
fn string_at(source: &str, byte: usize) -> Option<&str> {
    let line_start = source.get(..byte)?.rfind('\n').map_or(0, |at| at + 1);
    let line = source[line_start..].lines().next()?;
    let mut rest = line;
    loop {
        let start = rest.find(['\'', '"'])?;
        let quote = rest[start..].chars().next()?;
        let end = start + 1 + rest[start + 1..].find(quote)?;
        let from = line_start + line.len() - rest.len();
        if (from + start..=from + end).contains(&byte) {
            return Some(&rest[start + 1..end]);
        }
        rest = &rest[end + 1..];
    }
}

/// The package that the import of `path` is from: `@scope/name` of
/// `@scope/name/deep`. `None` for a path of the project's own and for what npm
/// takes for no name.
fn package_of(path: &str) -> Option<&str> {
    let slashes = if path.starts_with('@') { 2 } else { 1 };
    let name = path.match_indices('/').nth(slashes - 1).map_or(path, |(end, _)| &path[..end]);
    let is_part = |part: &str| {
        part.starts_with(|c: char| c.is_ascii_lowercase() || c.is_ascii_digit())
            && part.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '-' | '_' | '.'))
    };
    let is_name = match name.strip_prefix('@') {
        Some(scoped) => scoped.split_once('/').is_some_and(|(scope, name)| is_part(scope) && is_part(name)),
        None => is_part(name),
    };
    is_name.then_some(name)
}

fn is_version(text: &str) -> bool {
    text.starts_with(|c: char| c.is_ascii_digit()) && text.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '+'))
}

#[cfg(test)]
#[path = "npm_packages_test.rs"]
mod npm_packages_test;
