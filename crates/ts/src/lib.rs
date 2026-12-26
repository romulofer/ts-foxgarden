//! JavaScript, TypeScript, HTML, CSS, SCSS and Less support for FoxGarden, as an extension.
//!
//! Contributes the languages the web is written in — JavaScript (with
//! JSX), TypeScript, TSX, HTML, CSS, Sass's SCSS and Less — each with its tree-sitter grammar,
//! highlight query, node kinds for sticky scroll and folding, and file icon.
//! Language servers for them (found in the project's `node_modules`, on `PATH`, or in a Node
//! version manager's or npm's global folder).
//! A `node` build tool with no compile step runs a script, with a run marker on its
//! `require.main === module` (or `import.meta.main`) guard, a ▶ on each Jest, Vitest, Bun, Playwright
//! or `node:test` test and group, and each script of a
//! `package.json`, and of each workspace member it names, is a task in the command palette; the
//! `dev`, `start` or `serve` one is what running the project runs.
//!
//! HTML and CSS belong here rather than in a framework extension: a Svelte
//! component, a Vue file and a plain page all embed them.

use std::path::{Path, PathBuf};

use fg_extension::emmet::Abbreviation;
use fg_extension::{
    AnalyzerFinding, AnalyzerRun, ScaffoldSpec, AttributeQuotes, MarkupNames,
    BuildTask, BuildToolContribution, CommandSpec, ProjectTask, RunKind, RunSpec, RunTarget, RunTask, TestCase, TestFailureLocation, CURRENT_SCHEMA_VERSION, Capability, Contributions, Extension, ExtensionManifest, FileIcon, GrammarContribution, GrammarSource,
    CommentTokens, CompletionSite, DebugAdapterAddress, DebugAttach, DebugTarget, DebugVariablePath, FetchText, InjectionContribution, LanguageContribution, LanguageId, LibrarySearch, LintFinding, Linter, ModulePathSite, ModulePathTargets, NodeKinds, ProjectFix, ResolvedServerStart, SaveEdit, ScriptInterpreters, ServerStartContext, TagClose,
};

mod biome;
mod compiler;
mod components;
mod config_aliases;
mod debug;
mod debug_variables;
mod eslint;
mod jest_report;
mod json;
mod jsx;
mod junit;
mod main_guard;
mod markup;
mod module_aliases;
mod module_paths;
mod node_builtins;
mod node_global;
mod npm_install;
mod npm_packages;
mod packages;
mod prettier;
mod report;
mod rerun;
mod run;
mod scaffold;
mod scripts;
mod semicolons;
mod shell;
mod test_entry;
mod workspaces;
mod server;

pub use json::JsonExtension;
pub use shell::ShellExtension;
use node_global::NodeEnv;

pub const JAVASCRIPT: &str = "javascript";
pub const TYPESCRIPT: &str = "typescript";
/// Named the way the Language Server Protocol names it, since the id is also the
/// `languageId` a server is told a document has.
pub const TSX: &str = "typescriptreact";
pub const HTML: &str = "html";
pub const CSS: &str = "css";
pub const SCSS: &str = "scss";
pub const LESS: &str = "less";
/// The build tool that runs a Node project: there is nothing to build, so it only
/// launches scripts.
pub const NODE_TOOL: &str = "node";

pub struct TsExtension;

impl Extension for TsExtension {
    fn manifest(&self) -> ExtensionManifest {
        ExtensionManifest {
            id: "ts".to_string(),
            name: "JavaScript and TypeScript".to_string(),
            version: env!("CARGO_PKG_VERSION").to_string(),
            schema_version: CURRENT_SCHEMA_VERSION,
        }
    }

    /// The language servers are programs this extension starts, and installs.
    fn capabilities(&self) -> Vec<Capability> {
        vec![Capability::ProcessExec, Capability::DownloadFile]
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

    fn run_targets(&self, language_id: &str, tree: &tree_sitter::Tree, source: &str, file: &Path) -> Vec<RunTarget> {
        if [JAVASCRIPT, TYPESCRIPT, TSX].contains(&language_id) {
            let mut targets = main_guard::main_guard(tree, source, file);
            targets.extend(test_entry::test_targets(tree, source, file));
            targets.sort_by_key(|target| target.line);
            targets
        } else {
            Vec::new()
        }
    }

    /// A test run of the file alone runs all of its tests (`run::test_command`).
    fn file_test_filter(&self, file: &Path, targets: &[RunTarget]) -> Option<String> {
        targets.iter().any(|target| target.kind != RunKind::Main).then(|| file.display().to_string())
    }

    /// There is nothing to compile.
    fn build_command(&self, tool_id: &str, project_root: &Path, task: BuildTask) -> Option<CommandSpec> {
        (tool_id == NODE_TOOL && task == BuildTask::Test).then(|| run::all_tests_command(project_root).0)
    }

    fn test_command(&self, tool_id: &str, project_root: &Path, filter: &str) -> Option<CommandSpec> {
        (tool_id == NODE_TOOL).then(|| run::test_command(project_root, filter))
    }

    fn with_test_runtime_arguments(&self, tool_id: &str, command: CommandSpec, arguments: &[String]) -> Option<Result<CommandSpec, String>> {
        (tool_id == NODE_TOOL).then(|| Ok(run::with_runtime_options(command, arguments)))
    }

    fn test_results(&self, tool_id: &str, project_root: &Path) -> Vec<TestCase> {
        if tool_id == NODE_TOOL { report::results(project_root) } else { Vec::new() }
    }

    fn test_failure_location(&self, tool_id: &str, project_root: &Path, case: &TestCase) -> Option<TestFailureLocation> {
        (tool_id == NODE_TOOL).then(|| report::failure_location(project_root, case)).flatten()
    }

    fn failed_tests_filter(&self, tool_id: &str, project_root: &Path, failed: &[&TestCase], ran: Option<&str>) -> Option<String> {
        (tool_id == NODE_TOOL).then(|| rerun::failed_filter(project_root, failed, ran?)).flatten()
    }

    fn project_tasks(&self, project_root: &Path) -> Vec<ProjectTask> {
        scripts::tasks(project_root)
    }

    fn task_command(&self, tool_id: &str, project_root: &Path, arguments: &[String]) -> Option<CommandSpec> {
        (tool_id == NODE_TOOL).then(|| scripts::command(project_root, arguments))
    }

    fn run_tasks(&self, tool_id: &str, project_root: &Path) -> Vec<RunTask> {
        if tool_id == NODE_TOOL { scripts::run_tasks(project_root) } else { Vec::new() }
    }

    fn run_tool(&self, project_root: &Path, entry_point: &str) -> Option<String> {
        run::is_script(project_root, entry_point).then(|| NODE_TOOL.to_string())
    }

    fn run_command(&self, tool_id: &str, project_root: &Path, run: &RunSpec) -> Option<Result<CommandSpec, String>> {
        (tool_id == NODE_TOOL).then(|| Ok(run::command(project_root, run)))
    }

    fn debug_command(&self, tool_id: &str, project_root: &Path, target: DebugTarget<'_>, port: u16) -> Option<Result<CommandSpec, String>> {
        (tool_id == NODE_TOOL).then(|| debug::command(project_root, target, port)).flatten()
    }

    fn debug_adapter_command(&self, adapter_id: &str, project_root: &Path, launcher: Option<&Path>) -> Option<Result<CommandSpec, String>> {
        (adapter_id == debug::ADAPTER).then_some(Ok(debug::adapter_command(project_root, launcher?)))
    }

    fn debug_adapter_address(&self, adapter_id: &str, answer: &str) -> Option<DebugAdapterAddress> {
        (adapter_id == debug::ADAPTER).then(|| debug::address(answer)).flatten()
    }

    fn debug_attach_arguments(&self, adapter_id: &str, attach: &DebugAttach) -> Option<String> {
        (adapter_id == debug::ADAPTER).then(|| debug::attach_arguments(attach))
    }

    fn debug_variable_path(&self, language_id: &str, tree: &tree_sitter::Tree, source: &str, byte: usize, paused_byte: usize) -> Option<DebugVariablePath> {
        let is_script = [JAVASCRIPT, TYPESCRIPT, TSX].contains(&language_id);
        is_script.then(|| debug_variables::variable_path(tree, source, byte, paused_byte)).flatten()
    }

    fn save_action_edits(&self, action_id: &str, language_id: &str, tree: &tree_sitter::Tree, source: &str) -> Vec<SaveEdit> {
        if action_id == semicolons::SEMICOLONS_ACTION && [JAVASCRIPT, TYPESCRIPT, TSX].contains(&language_id) {
            semicolons::missing_semicolons(tree, source)
        } else {
            Vec::new()
        }
    }

    fn formatter(&self, language_id: &str, project_root: &Path, file: &Path) -> Option<Result<CommandSpec, String>> {
        biome::formatter(language_id, project_root, file).or_else(|| prettier::formatter(language_id, project_root, file))
    }

    fn linters(&self, language_id: &str, project_root: &Path, file: &Path) -> Vec<Linter> {
        let linters = [biome::linter(language_id, project_root, file), eslint::linter(language_id, project_root, file)];
        linters.into_iter().flatten().collect()
    }

    fn is_linter_config(&self, file: &Path) -> bool {
        biome::is_config(file) || eslint::is_config(file)
    }

    fn lint_findings(&self, linter: &Linter, source: &str, stdout: &str, stderr: &str) -> Result<Vec<LintFinding>, String> {
        match linter.name.as_str() {
            biome::NAME => biome::findings(linter, source, stdout, stderr),
            _ => eslint::findings(source, stdout, stderr),
        }
    }

    fn module_path_site(&self, language_id: &str, tree: &tree_sitter::Tree, source: &str, byte: usize) -> Option<ModulePathSite> {
        module_paths::site(language_id, tree, source, byte)
    }

    fn module_path_targets(&self, language_id: &str, file: &Path, typed: &str) -> ModulePathTargets {
        module_paths::targets(language_id, file, typed)
    }

    /// Less's grammar does not know all of Less (a detached ruleset, `~"..."`),
    /// so what it does not read is left to the language server to mark.
    fn is_misread(&self, language_id: &str, _source: &str, _error: std::ops::Range<usize>) -> bool {
        language_id == LESS
    }

    fn scaffold_files(&self, spec: &ScaffoldSpec) -> Option<Vec<(PathBuf, String)>> {
        scaffold::files(spec)
    }

    fn new_file_template(&self, _language_id: &str, _project_root: &Path, file: &Path) -> Option<String> {
        components::react(file)
    }

    fn project_analyzer(&self, analyzer_id: &str, project_root: &Path) -> Option<PathBuf> {
        (analyzer_id == compiler::TSC).then(|| compiler::program(project_root)).flatten()
    }

    fn run_analyzer(&self, _analyzer_id: &str, run: &AnalyzerRun) -> Result<Vec<AnalyzerFinding>, String> {
        compiler::run(run)
    }

    fn library_search(&self, language_id: &str, _project_root: &Path, file: &Path, source: &str, byte: usize) -> Option<LibrarySearch> {
        npm_packages::search(language_id, file, source, byte)
    }

    fn found_libraries(&self, search: &LibrarySearch, fetch: &FetchText) -> Result<Vec<ProjectFix>, String> {
        npm_packages::found(search, fetch)
    }

    fn apply_project_fix(&self, fix: &ProjectFix, text: &str) -> Option<String> {
        npm_packages::apply(fix, text)
    }

    fn completion_site(&self, language_id: &str, tree: &tree_sitter::Tree, source: &str, byte: usize) -> Option<CompletionSite> {
        markup::completion_site(language_id, tree, source, byte)
    }

    fn markup_names(&self, language_id: &str, tree: &tree_sitter::Tree, source: &str, byte: usize) -> Option<MarkupNames> {
        markup::markup_names(language_id, tree, source, byte)
    }

    fn abbreviation(&self, language_id: &str, tree: &tree_sitter::Tree, source: &str, byte: usize) -> Option<Abbreviation> {
        markup::abbreviation(language_id, tree, source, byte)
    }

    fn attribute_quotes(&self, language_id: &str, tree: &tree_sitter::Tree, source: &str, byte: usize) -> Option<AttributeQuotes> {
        markup::attribute_quotes(language_id, tree, source, byte)
    }

    fn closing_tag(&self, language_id: &str, tree: &tree_sitter::Tree, source: &str, byte: usize) -> Option<TagClose> {
        markup::closing_tag(language_id, tree, source, byte)
    }

    fn contributions(&self) -> Contributions {
        Contributions {
            save_actions: vec![semicolons::contribution()],
            analyzers: vec![compiler::contribution()],
            scaffolds: scaffold::contributions(),
            project_settings: vec![run::playwright_setting()],
            build_tools: vec![BuildToolContribution {
                id: NODE_TOOL.to_string(),
                display_name: "Node.js".to_string(),
                marker_files: vec!["package.json".to_string()],
            }],
            language_servers: server::contributions(),
            debug_adapters: vec![debug::contribution()],
            injections: vec![
                InjectionContribution { language_id: LanguageId::from(HTML), query: HTML_INJECTIONS.to_string() },
                InjectionContribution { language_id: LanguageId::from(JAVASCRIPT), query: format!("{TEMPLATE_INJECTIONS}{JSX_INJECTIONS}") },
                InjectionContribution { language_id: LanguageId::from(TYPESCRIPT), query: TEMPLATE_INJECTIONS.to_string() },
                InjectionContribution { language_id: LanguageId::from(TSX), query: format!("{TEMPLATE_INJECTIONS}{JSX_INJECTIONS}") },
            ],
            languages: vec![
                language(JAVASCRIPT, "JavaScript", &["js", "mjs", "cjs", "jsx"], CommentTokens::c_style()),
                language(TYPESCRIPT, "TypeScript", &["ts", "mts", "cts"], CommentTokens::c_style()),
                language(TSX, "TSX", &["tsx"], CommentTokens::c_style()),
                language(HTML, "HTML", &["html", "htm"], CommentTokens::block("<!--", "-->")),
                // PostCSS has no syntax of its own: its plugins read CSS.
                language(CSS, "CSS", &["css", "pcss", "postcss"], CommentTokens::block("/*", "*/")),
                language(SCSS, "SCSS", &["scss"], CommentTokens::c_style()),
                language(LESS, "Less", &["less"], CommentTokens::c_style()),
            ],
            grammars: vec![
                GrammarContribution {
                    language_id: JAVASCRIPT.to_string(),
                    source: GrammarSource::Builtin(tree_sitter_javascript::LANGUAGE),
                    highlight_query: Some(joined(&[
                        tree_sitter_javascript::HIGHLIGHT_QUERY,
                        REGEX_HIGHLIGHTS,
                        tree_sitter_javascript::JSX_HIGHLIGHT_QUERY,
                    ])),
                    node_kinds: script_node_kinds(),
                },
                // TypeScript's own query only covers what TypeScript adds to
                // JavaScript, so it follows JavaScript's, the way its grammar
                // extends JavaScript's.
                GrammarContribution {
                    language_id: TYPESCRIPT.to_string(),
                    source: GrammarSource::Builtin(tree_sitter_typescript::LANGUAGE_TYPESCRIPT),
                    highlight_query: Some(joined(&[
                        tree_sitter_javascript::HIGHLIGHT_QUERY,
                        REGEX_HIGHLIGHTS,
                        tree_sitter_typescript::HIGHLIGHTS_QUERY,
                    ])),
                    node_kinds: script_node_kinds(),
                },
                GrammarContribution {
                    language_id: TSX.to_string(),
                    source: GrammarSource::Builtin(tree_sitter_typescript::LANGUAGE_TSX),
                    highlight_query: Some(joined(&[
                        tree_sitter_javascript::HIGHLIGHT_QUERY,
                        REGEX_HIGHLIGHTS,
                        tree_sitter_javascript::JSX_HIGHLIGHT_QUERY,
                        tree_sitter_typescript::HIGHLIGHTS_QUERY,
                    ])),
                    node_kinds: script_node_kinds(),
                },
                GrammarContribution {
                    language_id: HTML.to_string(),
                    source: GrammarSource::Builtin(tree_sitter_html::LANGUAGE),
                    highlight_query: Some(tree_sitter_html::HIGHLIGHTS_QUERY.to_string()),
                    node_kinds: html_node_kinds(),
                },
                GrammarContribution {
                    language_id: CSS.to_string(),
                    source: GrammarSource::Builtin(tree_sitter_css::LANGUAGE),
                    highlight_query: Some(tree_sitter_css::HIGHLIGHTS_QUERY.to_string()),
                    node_kinds: css_node_kinds(),
                },
                // SCSS's grammar extends CSS's, and its own query only covers
                // what SCSS adds (variables, mixins, control flow).
                GrammarContribution {
                    language_id: SCSS.to_string(),
                    source: GrammarSource::Builtin(SCSS_LANGUAGE),
                    highlight_query: Some(joined(&[tree_sitter_css::HIGHLIGHTS_QUERY, tree_sitter_scss::HIGHLIGHTS_QUERY])),
                    node_kinds: css_node_kinds(),
                },
                // Its crate's own query colors every name of a value a variable.
                GrammarContribution {
                    language_id: LESS.to_string(),
                    source: GrammarSource::Builtin(LESS_LANGUAGE),
                    highlight_query: Some(joined(&[tree_sitter_css::HIGHLIGHTS_QUERY, LESS_HIGHLIGHTS])),
                    node_kinds: css_node_kinds(),
                },
            ],
            // Nerd Fonts devicons and seti glyphs.
            script_interpreters: vec![
                ScriptInterpreters::new(JAVASCRIPT, &["node", "nodejs"]),
                ScriptInterpreters::new(TYPESCRIPT, &["bun", "deno", "tsx", "ts-node"]),
            ],
            file_icons: vec![
                icon(JAVASCRIPT, '\u{e74e}'),
                icon(TYPESCRIPT, '\u{e628}'),
                icon(TSX, '\u{e7ba}'),
                icon(HTML, '\u{e736}'),
                icon(CSS, '\u{e749}'),
                icon(SCSS, '\u{e74b}'),
                icon(LESS, '\u{e758}'),
            ],
            ..Contributions::default()
        }
    }
}

// Nothing else of the crate is used, and it would not be linked.
use tree_sitter_less as _;

// `tree-sitter-scss` and `tree-sitter-less` hand theirs over only as a
// `tree_sitter::Language`, not as the `LanguageFn` constant the other grammar crates export, so its C
// entry point is named here directly.
unsafe extern "C" {
    fn tree_sitter_scss() -> *const ();
    fn tree_sitter_less() -> *const ();
}

/// The SCSS grammar, as the other grammars' `LANGUAGE` constants give theirs.
const SCSS_LANGUAGE: tree_sitter_language::LanguageFn = unsafe { tree_sitter_language::LanguageFn::from_raw(tree_sitter_scss) };
const LESS_LANGUAGE: tree_sitter_language::LanguageFn = unsafe { tree_sitter_language::LanguageFn::from_raw(tree_sitter_less) };

/// The slashes of a regular expression are part of it, no division.
const REGEX_HIGHLIGHTS: &str = r#"(regex "/" @string.special)"#;

/// What Less adds to CSS.
const LESS_HIGHLIGHTS: &str = r#"
(js_comment) @comment
(variable) @variable
(function_name) @function
(plain_value) @string
"#;

/// A `<script>` in an HTML page is JavaScript and a `<style>` is CSS.
const HTML_INJECTIONS: &str = r#"
((script_element (raw_text) @injection.content)
 (#set! injection.language "javascript"))

((style_element (raw_text) @injection.content)
 (#set! injection.language "css"))
"#;

/// CSS in the template literals of the common CSS-in-JS libraries (`css`,
/// `keyframes`, `createGlobalStyle`, `styled.tag`, `styled(Component)`, and the
/// body of a `<style>` element, which only a grammar with JSX has), and HTML in an `html` tagged template. A
/// comment before any other template names the language of what it holds (`/* css */`). Each
/// text fragment between `${}` substitutions is embedded on its own.
const TEMPLATE_INJECTIONS: &str = r#"
((call_expression
   function: (identifier) @_tag
   arguments: (template_string (string_fragment) @injection.content))
 (#any-of? @_tag "css" "keyframes" "createGlobalStyle")
 (#set! injection.language "css"))

((call_expression
   function: (member_expression object: (identifier) @_tag)
   arguments: (template_string (string_fragment) @injection.content))
 (#eq? @_tag "styled")
 (#set! injection.language "css"))

((call_expression
   function: (call_expression function: (identifier) @_tag)
   arguments: (template_string (string_fragment) @injection.content))
 (#eq? @_tag "styled")
 (#set! injection.language "css"))

((call_expression
   function: (identifier) @_tag
   arguments: (template_string (string_fragment) @injection.content))
 (#eq? @_tag "html")
 (#set! injection.language "html"))

(_ (comment) @_tag . (template_string (string_fragment) @injection.content)
 (#match? @_tag "^/[*]+ *css *[*]/$")
 (#set! injection.language "css"))

(_ (comment) @_tag . (template_string (string_fragment) @injection.content)
 (#match? @_tag "^/[*]+ *html *[*]/$")
 (#set! injection.language "html"))

(_ (comment) @_tag . (template_string (string_fragment) @injection.content)
 (#match? @_tag "^/[*]+ *(js|javascript) *[*]/$")
 (#set! injection.language "javascript"))

(_ (comment) @_tag . (template_string (string_fragment) @injection.content)
 (#match? @_tag "^/[*]+ *(ts|typescript) *[*]/$")
 (#set! injection.language "typescript"))

(_ (comment) @_tag . (template_string (string_fragment) @injection.content)
 (#match? @_tag "^/[*]+ *json *[*]/$")
 (#set! injection.language "json"))
"#;

/// A `<style>{`...`}</style>` element, and a `<script>` alike: only the grammars
/// with JSX have the node.
const JSX_INJECTIONS: &str = r#"
((jsx_element
   open_tag: (jsx_opening_element name: (identifier) @_tag)
   (jsx_expression (template_string (string_fragment) @injection.content)))
 (#eq? @_tag "style")
 (#set! injection.language "css"))

((jsx_element
   open_tag: (jsx_opening_element name: (identifier) @_tag)
   (jsx_expression (template_string (string_fragment) @injection.content)))
 (#eq? @_tag "script")
 (#set! injection.language "javascript"))
"#;

fn language(id: &str, display_name: &str, extensions: &[&str], comments: CommentTokens) -> LanguageContribution {
    LanguageContribution {
        id: LanguageId::from(id),
        display_name: display_name.to_string(),
        file_extensions: extensions.iter().map(|e| (*e).to_string()).collect(),
        filename_patterns: Vec::new(),
        comments,
    }
}

fn icon(language_id: &str, glyph: char) -> FileIcon {
    FileIcon { language_id: language_id.to_string(), glyph }
}

fn joined(queries: &[&str]) -> String {
    queries.join("\n")
}

fn names(kinds: &[&str]) -> Vec<String> {
    kinds.iter().map(|k| (*k).to_string()).collect()
}

/// Shared by JavaScript, TypeScript and TSX, whose grammars name these alike:
/// a declaration's header is pinned while its body scrolls, and the bodies fold.
/// `interface_body` is TypeScript's; JavaScript's grammar has no such node,
/// which is harmless to list.
fn script_node_kinds() -> NodeKinds {
    NodeKinds {
        scopes: names(&[
            "class_declaration",
            "abstract_class_declaration",
            "interface_declaration",
            "enum_declaration",
            "function_declaration",
            "generator_function_declaration",
            "method_definition",
        ]),
        foldable: names(&["statement_block", "class_body", "interface_body", "object_type", "enum_body", "switch_body", "comment"]),
        import: Some("import_statement".to_string()),
    }
}

/// An element folds from its start tag to its end tag; no element is pinned,
/// since a page's nesting is deep and its opening tags say little.
fn html_node_kinds() -> NodeKinds {
    NodeKinds { scopes: Vec::new(), foldable: names(&["element", "comment"]), import: None }
}

/// A rule pins its selector line; a block, an at-rule's body or a comment folds.
fn css_node_kinds() -> NodeKinds {
    NodeKinds { scopes: names(&["rule_set", "media_statement"]), foldable: names(&["block", "comment"]), import: None }
}

#[cfg(test)]
#[path = "lib_test.rs"]
mod lib_test;
