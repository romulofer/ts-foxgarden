//! JSON's language server, as an extension of its own: the language is one of
//! the editor's common file types, not the web's, and the server is one of the
//! package that also has HTML's and CSS's (`server`).
//!
//! What a file may hold is told by its schema: the one it names in `$schema`, or
//! that of its name (`SCHEMAS`). The server downloads both itself.

use std::path::Path;

use fg_extension::{
    CURRENT_SCHEMA_VERSION, Capability, CommandSpec, CompletionSite, Contributions, Extension, ExtensionManifest, ResolvedServerStart,
    ServerStartContext, strip_json_comments,
};
use tree_sitter::Tree;

use crate::node_global::NodeEnv;
use crate::{npm_install, server};

const LANGUAGES: [&str; 2] = ["json", "jsonc"];

/// The schemas at schemastore.org of the files that seldom name theirs, by their
/// names.
const SCHEMAS: [(&str, &[&str]); 6] = [
    ("package", &["package.json"]),
    ("tsconfig", &["tsconfig.json", "tsconfig.*.json"]),
    ("jsconfig", &["jsconfig.json", "jsconfig.*.json"]),
    ("eslintrc", &[".eslintrc.json"]),
    ("babelrc", &[".babelrc.json", "babel.config.json"]),
    ("prettierrc", &[".prettierrc.json"]),
];

pub struct JsonExtension;

impl Extension for JsonExtension {
    fn manifest(&self) -> ExtensionManifest {
        ExtensionManifest {
            id: "json".to_string(),
            name: "JSON schemas".to_string(),
            version: env!("CARGO_PKG_VERSION").to_string(),
            schema_version: CURRENT_SCHEMA_VERSION,
        }
    }

    fn capabilities(&self) -> Vec<Capability> {
        vec![Capability::ProcessExec, Capability::DownloadFile]
    }

    fn contributions(&self) -> Contributions {
        Contributions { language_servers: vec![server::json_contribution()], ..Contributions::default() }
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

    /// Every project has some JSON, and it is colored and folded without.
    fn is_server_optional(&self, _server_id: &str) -> bool {
        true
    }

    fn server_settings(&self, server_id: &str, project_root: &Path) -> Option<String> {
        (server_id == server::JSON_SERVER).then(|| settings(project_root))
    }

    /// Without a network no schema can be downloaded, which is no problem of the
    /// file's. One of the project's own that is not there stays marked.
    fn is_spurious_server_diagnostic(&self, _project_root: &Path, file: &Path, _code: &str, message: &str) -> bool {
        let is_json = || file.extension().is_some_and(|extension| extension.to_string_lossy().starts_with("json"));
        ["Unable to load schema from 'http", "Problems loading reference 'http"].iter().any(|start| message.starts_with(start)) && is_json()
    }

    fn completion_tail(&self, language_id: &str, source: &str, byte: usize) -> Option<&'static str> {
        (LANGUAGES.contains(&language_id) && ends_a_bare_key(source, byte)).then_some(": ")
    }

    fn completion_site(&self, language_id: &str, tree: &Tree, source: &str, byte: usize) -> Option<CompletionSite> {
        LANGUAGES.contains(&language_id).then(|| completion_site(tree, source, byte)).flatten()
    }
}

fn settings(project_root: &Path) -> String {
    let known = SCHEMAS.iter().map(|(name, files)| serde_json::json!({ "fileMatch": files, "url": format!("https://www.schemastore.org/{name}.json") }));
    let schemas: Vec<serde_json::Value> = own_schemas(project_root).into_iter().chain(known).collect();
    serde_json::json!({ "json": { "validate": { "enable": true }, "schemas": schemas } }).to_string()
}

/// The `json.schemas` of the project's `.vscode/settings.json`: a schema's
/// address or path, or the schema itself, and the files it is for.
fn own_schemas(project_root: &Path) -> Vec<serde_json::Value> {
    let read = || {
        let text = std::fs::read_to_string(project_root.join(".vscode/settings.json")).ok()?;
        let settings: serde_json::Value = serde_json::from_str(&strip_json_comments(&text)).ok()?;
        settings.get("json.schemas")?.as_array().cloned()
    };
    let mut schemas = read().unwrap_or_default();
    for (at, schema) in schemas.iter_mut().enumerate() {
        let Some(schema) = schema.as_object_mut() else { continue };
        let url = schema.get("url").and_then(serde_json::Value::as_str).map(|url| match url {
            url if url.contains("://") => url.to_string(),
            path => file_url(&project_root.join(path.trim_start_matches("./").trim_start_matches('/'))),
        });
        // The server knows a schema by its address, one written out there too.
        let url = url.unwrap_or_else(|| format!("vscode://schemas/custom/{at}"));
        schema.insert("url".to_string(), url.into());
    }
    schemas
}

/// `path` as an address, what a URL has another use for escaped.
fn file_url(path: &Path) -> String {
    let path = path.display().to_string().replace('\\', "/");
    let mut url = String::from(if path.starts_with('/') { "file://" } else { "file:///" });
    for byte in path.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'/' | b':' | b'-' | b'_' | b'.' | b'~' => url.push(byte as char),
            byte => url.push_str(&format!("%{byte:02X}")),
        }
    }
    url
}

/// Whether what ends at `byte` is a key that no `:` follows. The server writes
/// one of several types so, having no value to put behind it.
fn ends_a_bare_key(source: &str, byte: usize) -> bool {
    let (Some(before), Some(after)) = (source.get(..byte), source.get(byte..)) else { return false };
    if !before.ends_with('"') || after.trim_start().starts_with(':') {
        return false;
    }
    let mut open = Vec::new();
    let mut last = ' ';
    // What came before the string that ends last, and where it ends.
    let mut string = None;
    let mut chars = before.char_indices().peekable();
    while let Some((_, c)) = chars.next() {
        match c {
            '"' => {
                let mut end = None;
                while let Some((at, c)) = chars.next() {
                    match c {
                        '\\' => drop(chars.next()),
                        '"' => {
                            end = Some(at + 1);
                            break;
                        }
                        _ => {}
                    }
                }
                string = end.map(|end| (last, end));
                last = '"';
            }
            '/' if chars.peek().is_some_and(|(_, next)| *next == '/') => drop(chars.by_ref().find(|(_, c)| *c == '\n')),
            '/' if chars.peek().is_some_and(|(_, next)| *next == '*') => {
                let mut previous = ' ';
                chars.next();
                chars.by_ref().find(|(_, c)| std::mem::replace(&mut previous, *c) == '*' && *c == '/');
            }
            '{' | '[' => {
                open.push(c);
                last = c;
            }
            '}' | ']' => {
                open.pop();
                last = c;
            }
            c if c.is_whitespace() => {}
            c => last = c,
        }
    }
    open.last() == Some(&'{') && string.is_some_and(|(last, end)| end == byte && matches!(last, '{' | ','))
}

/// A key or a value being typed, which the server alone knows: the whole string
/// up to `byte`, else the word before it. `None` in a comment and where nothing
/// is typed, so that an Enter after a `{` is a new line.
fn completion_site(tree: &Tree, source: &str, byte: usize) -> Option<CompletionSite> {
    let before = source.get(..byte)?;
    let mut node = tree.root_node().descendant_for_byte_range(byte.checked_sub(1)?, byte)?;
    loop {
        match node.kind() {
            "comment" => return None,
            "string" => {
                let is_inside = node.start_byte() < byte && (byte < node.end_byte() || !is_closed(&source[node.byte_range()]));
                return is_inside.then_some(CompletionSite { word_start: node.start_byte() + 1, server_only: true });
            }
            _ => {}
        }
        let Some(parent) = node.parent() else { break };
        node = parent;
    }
    let word = before.trim_end_matches(|c: char| c.is_alphanumeric() || matches!(c, '_' | '-' | '$'));
    (word.len() < byte).then_some(CompletionSite { word_start: word.len(), server_only: true })
}

/// Whether `string` has its closing quote.
fn is_closed(string: &str) -> bool {
    string.len() > 1 && string.ends_with('"')
}

#[cfg(test)]
#[path = "json_test.rs"]
mod json_test;
