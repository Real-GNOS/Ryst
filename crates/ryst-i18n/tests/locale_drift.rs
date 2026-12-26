//! Catalog drift checks.
//!
//! A translation rots the moment the source gains a message nobody translated.
//! These tests make that a build failure instead of a runtime `-` in the UI:
//! every shipped locale must define exactly the same ids, with the same
//! variables, and ids must follow the naming rule in `AGENTS.md` §4.

use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::PathBuf,
};

use fluent_syntax::{ast, parser};

use ryst_i18n::{CATALOG_FILE, SHIPPED_LOCALES, SOURCE_LOCALE, dev_locales_dir};

/// Everything one catalog defines.
#[derive(Default)]
struct Catalog {
    /// id → variable names, for messages.
    messages: BTreeMap<String, BTreeSet<String>>,
    /// id → variable names, for terms.
    terms: BTreeMap<String, BTreeSet<String>>,
    /// id → attribute names.
    attributes: BTreeMap<String, BTreeSet<String>>,
}

fn catalog_path(tag: &str) -> PathBuf {
    dev_locales_dir().join(tag).join(CATALOG_FILE)
}

fn parse_catalog(tag: &str) -> Catalog {
    let path = catalog_path(tag);
    let source = fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let resource = parser::parse(source).unwrap_or_else(|(_, errors)| {
        panic!("{tag}: {} syntax error(s): {errors:?}", errors.len())
    });

    let mut catalog = Catalog::default();
    for entry in resource.body {
        match entry {
            ast::Entry::Message(message) => {
                let id = message.id.name.to_string();
                let mut vars = BTreeSet::new();
                if let Some(value) = &message.value {
                    collect_vars(value, &mut vars);
                }
                let mut attrs = BTreeSet::new();
                for attribute in &message.attributes {
                    attrs.insert(attribute.id.name.to_string());
                    collect_vars(&attribute.value, &mut vars);
                }
                catalog.messages.insert(id.clone(), vars);
                if !attrs.is_empty() {
                    catalog.attributes.insert(id, attrs);
                }
            }
            ast::Entry::Term(term) => {
                let id = term.id.name.to_string();
                let mut vars = BTreeSet::new();
                collect_vars(&term.value, &mut vars);
                for argument in &term.attributes {
                    collect_vars(&argument.value, &mut vars);
                }
                catalog.terms.insert(id, vars);
            }
            ast::Entry::Junk { content } => panic!("{tag}: unparsable entry {content:?}"),
            ast::Entry::Comment(_)
            | ast::Entry::ResourceComment(_)
            | ast::Entry::GroupComment(_) => {}
        }
    }
    catalog
}

fn collect_vars(pattern: &ast::Pattern<String>, vars: &mut BTreeSet<String>) {
    for element in &pattern.elements {
        if let ast::PatternElement::Placeable { expression } = element {
            collect_expression(expression, vars);
        }
    }
}

fn collect_expression(expression: &ast::Expression<String>, vars: &mut BTreeSet<String>) {
    match expression {
        ast::Expression::Select { selector, variants } => {
            collect_inline(selector, vars);
            for variant in variants {
                collect_vars(&variant.value, vars);
            }
        }
        ast::Expression::Inline(inline) => collect_inline(inline, vars),
    }
}

fn collect_inline(inline: &ast::InlineExpression<String>, vars: &mut BTreeSet<String>) {
    match inline {
        ast::InlineExpression::VariableReference { id } => {
            vars.insert(id.name.to_string());
        }
        ast::InlineExpression::FunctionReference { arguments, .. }
        | ast::InlineExpression::TermReference {
            arguments: Some(arguments),
            ..
        } => {
            for argument in &arguments.positional {
                collect_inline(argument, vars);
            }
            for named in &arguments.named {
                collect_inline(&named.value, vars);
            }
        }
        ast::InlineExpression::Placeable { expression } => collect_expression(expression, vars),
        ast::InlineExpression::StringLiteral { .. }
        | ast::InlineExpression::NumberLiteral { .. }
        | ast::InlineExpression::MessageReference { .. } => {}
        _ => {}
    }
}

fn source() -> Catalog {
    parse_catalog(SOURCE_LOCALE)
}

#[test]
fn shipped_locales_all_exist() {
    for tag in SHIPPED_LOCALES {
        let path = catalog_path(tag);
        assert!(path.is_file(), "missing catalog: {}", path.display());
    }
}

#[test]
fn ids_match_the_source_catalog() {
    let source = source();
    let source_ids: BTreeSet<&String> = source.messages.keys().collect();
    for tag in SHIPPED_LOCALES.iter().filter(|tag| **tag != SOURCE_LOCALE) {
        let catalog = parse_catalog(tag);
        let ids: BTreeSet<&String> = catalog.messages.keys().collect();
        let missing: Vec<_> = source_ids.difference(&ids).map(|s| s.as_str()).collect();
        let extra: Vec<_> = ids.difference(&source_ids).map(|s| s.as_str()).collect();
        assert!(
            missing.is_empty() && extra.is_empty(),
            "{tag}: missing {missing:?}, extra {extra:?}"
        );
    }
}

#[test]
fn variables_match_per_message() {
    let source = source();
    for tag in SHIPPED_LOCALES.iter().filter(|tag| **tag != SOURCE_LOCALE) {
        let catalog = parse_catalog(tag);
        for (id, source_vars) in &source.messages {
            let Some(vars) = catalog.messages.get(id) else {
                continue; // reported by ids_match_the_source_catalog
            };
            assert_eq!(
                vars, source_vars,
                "{tag}/{id}: variables differ from {SOURCE_LOCALE}"
            );
        }
    }
}

#[test]
fn attributes_match_per_message() {
    let source = source();
    for tag in SHIPPED_LOCALES.iter().filter(|tag| **tag != SOURCE_LOCALE) {
        let catalog = parse_catalog(tag);
        for (id, source_attrs) in &source.attributes {
            let empty = BTreeSet::new();
            let attrs = catalog.attributes.get(id).unwrap_or(&empty);
            assert_eq!(attrs, source_attrs, "{tag}/{id}: attributes differ");
        }
    }
}

#[test]
fn ids_follow_the_naming_rule() {
    let source = source();
    for (id, _) in source.messages.iter().chain(source.terms.iter()) {
        assert!(
            !id.contains('.'),
            "{id}: dots are Fluent attribute syntax; separate levels with '-'"
        );
        let segments: Vec<&str> = id.split('-').collect();
        assert!(
            (2..=4).contains(&segments.len()),
            "{id}: needs 2 to 4 '-'-separated levels"
        );
        assert!(id.len() <= 60, "{id}: id longer than 60 characters");
        for segment in segments {
            assert!(
                !segment.is_empty()
                    && segment
                        .chars()
                        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit()),
                "{id}: level {segment:?} must be lowercase ascii (a-z, 0-9)"
            );
        }
    }
}

#[test]
fn no_empty_message_values() {
    for tag in SHIPPED_LOCALES {
        let path = catalog_path(tag);
        let source = fs::read_to_string(&path).expect("catalog exists");
        let resource = parser::parse(source).expect("catalog parses");
        for entry in resource.body {
            if let ast::Entry::Message(message) = entry
                && message.value.is_none()
                && message.attributes.is_empty()
            {
                panic!(
                    "{tag}: {} has neither a value nor attributes",
                    message.id.name
                );
            }
        }
    }
}
