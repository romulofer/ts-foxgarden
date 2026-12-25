//! JSON's language server, as an extension of its own: the language is one of
//! the editor's common file types, not the web's, and the server is one of the
//! package that also has HTML's and CSS's (`server`).
//!
//! What a file may hold is told by its schema: the one it names in `$schema`, or
//! that of its name (`SCHEMAS`). The server downloads both itself.

use std::path::Path;

use fg_extension::{
    CURRENT_SCHEMA_VERSION, Capability, CommandSpec, CompletionSite, Contributions, Extension, ExtensionManifest, ResolvedServerStart,
    ServerStartContext,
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

    fn server_settings(&self, server_id: &str, _project_root: &Path) -> Option<String> {
        (server_id == server::JSON_SERVER).then(settings)
    }

    fn completion_site(&self, language_id: &str, tree: &Tree, source: &str, byte: usize) -> Option<CompletionSite> {
        LANGUAGES.contains(&language_id).then(|| completion_site(tree, source, byte)).flatten()
    }
}

fn settings() -> String {
    let schemas: Vec<serde_json::Value> = SCHEMAS
        .iter()
        .map(|(name, files)| serde_json::json!({ "fileMatch": files, "url": format!("https://www.schemastore.org/{name}.json") }))
        .collect();
    serde_json::json!({ "json": { "validate": { "enable": true }, "schemas": schemas } }).to_string()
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
