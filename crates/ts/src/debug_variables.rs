//! Which of a paused program's variables a place in the source names
//! (`Extension::debug_variable_path`).
//!
//! The debugger lists the variables of one frame, block by block, and those of the
//! functions around it, by name. So a name counts only when it means the same
//! variable where the pointer is as it does where that frame is paused: the
//! `order` of another function or of a block that is not run now must not be given
//! this one's value.

use fg_extension::{DebugVariablePath, Walk, walk_tree};
use tree_sitter::{Node, Tree};

pub(crate) fn variable_path(tree: &Tree, source: &str, byte: usize, paused_byte: usize) -> Option<DebugVariablePath> {
    let node = node_at(tree, byte)?;
    let paused = node_at(tree, paused_byte)?;
    let mut root = whole_name(node)?;
    let mut names = Vec::new();
    while root.kind() == "member_expression" {
        names.push(text(root.child_by_field_name("property")?, source));
        root = root.child_by_field_name("object")?;
    }
    if !is_name(root) {
        return None;
    }
    let name = text(root, source);
    let scope = binding_scope(root, name, source);
    if scope != binding_scope(paused, name, source) {
        return None;
    }
    // A variable of a function around the paused one is there only if that one
    // uses it.
    let frame = function_of(paused);
    let is_around = scope != frame && !is_inside(scope, frame);
    if is_around && scope.parent().is_some() && !mentions(frame, name, source) {
        return None;
    }
    names.push(name);
    Some(DebugVariablePath::listed(names.into_iter().rev()))
}

/// The smallest node over the character at `byte`.
fn node_at(tree: &Tree, byte: usize) -> Option<Node<'_>> {
    tree.root_node().descendant_for_byte_range(byte, byte + 1)
}

fn text<'a>(node: Node, source: &'a str) -> &'a str {
    &source[node.byte_range()]
}

fn is_name(node: Node) -> bool {
    matches!(node.kind(), "identifier" | "this" | "shorthand_property_identifier" | "shorthand_property_identifier_pattern")
}

/// The expression that ends in `node`'s name (`order.id` for its `id`); `None`
/// when `node` does not name a variable.
fn whole_name(node: Node) -> Option<Node> {
    let parent = node.parent()?;
    let is = |field: &str| parent.child_by_field_name(field) == Some(node);
    match parent.kind() {
        "member_expression" if is("property") => Some(parent),
        "import_specifier" | "export_specifier" | "namespace_import" | "import_clause" => None,
        kind if (is_function(kind) || is_class(kind)) && is("name") => None,
        _ => is_name(node).then_some(node),
    }
}

fn is_function(kind: &str) -> bool {
    matches!(
        kind,
        "function_declaration" | "function_expression" | "arrow_function" | "method_definition" | "generator_function" | "generator_function_declaration"
    )
}

fn is_class(kind: &str) -> bool {
    matches!(kind, "class_declaration" | "abstract_class_declaration" | "class")
}

fn is_scope(node: Node) -> bool {
    is_function(node.kind())
        || matches!(
            node.kind(),
            "program" | "statement_block" | "for_statement" | "for_in_statement" | "catch_clause" | "switch_body" | "class" | "class_static_block"
        )
}

/// The innermost scope around `node`, or `node` itself.
fn scope_of(node: Node) -> Node {
    let mut scope = node;
    while !is_scope(scope) {
        let Some(parent) = scope.parent() else { break };
        scope = parent;
    }
    scope
}

/// The function the code at `node` runs in, or the file.
fn function_of(node: Node) -> Node {
    let mut function = node;
    while !is_function(function.kind()) {
        let Some(parent) = function.parent() else { break };
        function = parent;
    }
    function
}

fn is_inside(node: Node, outer: Node) -> bool {
    std::iter::successors(Some(node), |node| node.parent()).any(|node| node == outer)
}

/// The scope whose variable `name` is at `node`; the file for one bound nowhere,
/// too.
fn binding_scope<'tree>(node: Node<'tree>, name: &str, source: &str) -> Node<'tree> {
    let mut scope = scope_of(node);
    while let Some(parent) = scope.parent() {
        if binds(scope, name, source) {
            return scope;
        }
        scope = scope_of(parent);
    }
    scope
}

/// Whether `scope` itself, not one inside or around it, has a variable `name`.
fn binds(scope: Node, name: &str, source: &str) -> bool {
    if name == "this" {
        return is_function(scope.kind()) && scope.kind() != "arrow_function";
    }
    let is_function_scope = is_function(scope.kind());
    // A `var` is the whole function's, whatever block it is in.
    let takes_vars = is_function_scope;
    let mut is_bound = false;
    walk_tree(scope, |node, depth| {
        let kind = node.kind();
        let is_own = depth == 0 || node.parent().is_some_and(|parent| scope_of(parent) == scope);
        let named = |node: Node| node.child_by_field_name("name").is_some_and(|it| text(it, source) == name);
        if depth > 0 && (is_function(kind) || is_class(kind)) {
            // The name of a declaration is this scope's, that of an expression its own.
            is_bound |= is_own && kind.ends_with("_declaration") && named(node);
            return if is_bound { Walk::Stop } else { Walk::Skip };
        }
        match kind {
            "function_expression" | "generator_function" | "class" if depth == 0 => is_bound |= named(node),
            "lexical_declaration" if is_own => is_bound |= declares(node, name, source),
            "variable_declaration" if takes_vars => is_bound |= declares(node, name, source),
            "enum_declaration" if is_own => is_bound |= named(node),
            "for_in_statement" => {
                let is_var = node.child_by_field_name("kind").is_some_and(|kind| text(kind, source) == "var");
                let is_declared = node.child_by_field_name("kind").is_some() && node.child_by_field_name("left").is_some_and(|left| holds(left, name, source));
                is_bound |= is_declared && if is_var { takes_vars } else { depth == 0 };
            }
            "catch_clause" if depth == 0 => is_bound |= node.child_by_field_name("parameter").is_some_and(|it| holds(it, name, source)),
            _ => {}
        }
        if depth == 0 && is_function_scope {
            // `x => x` has a parameter without parentheses.
            is_bound |= ["parameters", "parameter"].into_iter().filter_map(|field| node.child_by_field_name(field)).any(|it| holds(it, name, source));
        }
        if is_bound { Walk::Stop } else { Walk::Descend }
    });
    is_bound
}

/// Whether `declaration`, a `const a = 1, { b } = c`, has the variable `name`.
fn declares(declaration: Node, name: &str, source: &str) -> bool {
    let mut cursor = declaration.walk();
    declaration.named_children(&mut cursor).any(|it| it.child_by_field_name("name").is_some_and(|pattern| holds(pattern, name, source)))
}

/// Whether `name` is a variable that `pattern` binds: not what a default value or a
/// type in it names.
fn holds(pattern: Node, name: &str, source: &str) -> bool {
    let mut is_held = false;
    walk_tree(pattern, |node, _| {
        let is_field = |field: &str| node.parent().is_some_and(|parent| parent.child_by_field_name(field) == Some(node));
        if node != pattern && (is_field("right") || is_field("value") && node.parent().is_some_and(|it| it.kind() != "pair_pattern") || node.kind() == "type_annotation" || node.kind() == "computed_property_name") {
            return Walk::Skip;
        }
        is_held |= matches!(node.kind(), "identifier" | "shorthand_property_identifier_pattern") && text(node, source) == name;
        if is_held { Walk::Stop } else { Walk::Descend }
    });
    is_held
}

fn mentions(scope: Node, name: &str, source: &str) -> bool {
    let mut is_mentioned = false;
    walk_tree(scope, |node, _| {
        is_mentioned |= is_name(node) && text(node, source) == name;
        if is_mentioned { Walk::Stop } else { Walk::Descend }
    });
    is_mentioned
}

#[cfg(test)]
#[path = "debug_variables_test.rs"]
mod debug_variables_test;
